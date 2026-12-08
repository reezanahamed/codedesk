//! `RemotePty`: terminals on a server, without the helper: they end when the
//! connection ends.
//!
//! Per session: a reader thread (stops reading while the UI is behind), the same
//! pump thread as local sessions, and two small tasks for input and size.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;

use core_common::limits::{
    PTY_COLORTERM, PTY_FLOW_HIGH_WATERMARK_BYTES, PTY_KILL_GRACE, PTY_TERM, SESSION_ID_ENV,
    SSH_TERMINAL_START_TIMEOUT,
};
use core_pty::{
    Event, ExitInfo, FlowControl, PtyBackend, PtyError, PtySession, PtySize, SessionCallbacks,
    SpawnOptions, UNKNOWN_EXIT_CODE, pump,
};
use russh::client::Msg;
use russh::{Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Sig};
use tokio::runtime::Handle;
use tokio::sync::{Notify, mpsc as async_mpsc, watch};
use tokio::time::error::Elapsed;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::connection::Connection;
use crate::exec::{accepted, quote, sh};

/// Starts terminals through one connection.
pub struct RemotePty {
    connection: Arc<Connection>,
    runtime: Handle,
}

impl fmt::Debug for RemotePty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemotePty").finish_non_exhaustive()
    }
}

impl RemotePty {
    /// `runtime` is the one the connection runs on.
    #[must_use]
    pub fn new(connection: Arc<Connection>, runtime: Handle) -> Self {
        Self {
            connection,
            runtime,
        }
    }
}

impl PtyBackend for RemotePty {
    /// Waits for the server: call it on a thread that may block, never in a task.
    fn spawn(
        &self,
        options: SpawnOptions,
        callbacks: SessionCallbacks,
    ) -> Result<Box<dyn PtySession>, PtyError> {
        let (channel, early) = self.runtime.block_on(open(&self.connection, &options))?;
        let session = RemoteSession::start(channel, early, options.size, &self.runtime, callbacks)?;
        tracing::info!("server terminal started");
        Ok(Box::new(session))
    }
}

pub(crate) fn spawn_error(error: impl fmt::Display) -> PtyError {
    PtyError::Spawn(error.to_string())
}

fn no_answer(_: Elapsed) -> PtyError {
    PtyError::Spawn("the server doesn't answer".into())
}

/// A channel with a running program, and output that came before we were ready.
/// A start that fails or takes too long closes its channel: russh doesn't close one
/// that is dropped, and servers allow only a few (`MaxSessions`).
async fn open(
    connection: &Connection,
    options: &SpawnOptions,
) -> Result<(Channel<Msg>, Vec<u8>), PtyError> {
    let deadline = Instant::now() + SSH_TERMINAL_START_TIMEOUT;
    let mut channel = timeout_at(deadline, connection.open_channel())
        .await
        .map_err(no_answer)?
        .map_err(spawn_error)?;
    let mut early = Vec::new();
    let started = timeout_at(deadline, start(&mut channel, &mut early, options))
        .await
        .map_err(no_answer)
        .and_then(|started| started);
    match started {
        Ok(()) => Ok((channel, early)),
        Err(error) => {
            // A connection that is gone or stuck: nothing to close then.
            let _ = timeout(PTY_KILL_GRACE, channel.close()).await;
            Err(error)
        }
    }
}

/// Asks for a terminal and starts the program in it.
async fn start(
    channel: &mut Channel<Msg>,
    early: &mut Vec<u8>,
    options: &SpawnOptions,
) -> Result<(), PtyError> {
    let (cols, rows) = (options.size.cols().into(), options.size.rows().into());
    channel
        .request_pty(true, PTY_TERM, cols, rows, 0, 0, &[])
        .await
        .map_err(spawn_error)?;
    accepted(channel, early, "a terminal")
        .await
        .map_err(spawn_error)?;
    // Many servers refuse this; programs then use fewer colors.
    channel
        .set_env(false, "COLORTERM", PTY_COLORTERM)
        .await
        .map_err(spawn_error)?;
    match command(options) {
        Some(command) => channel.exec(true, command).await,
        None => channel.request_shell(true).await,
    }
    .map_err(spawn_error)?;
    accepted(channel, early, "the shell")
        .await
        .map_err(spawn_error)
}

/// What the server's shell must run; `None` = just the login shell. Variables are part
/// of the command, because servers refuse unknown ones.
fn command(options: &SpawnOptions) -> Option<String> {
    let start = match &options.shell {
        Some(shell) => {
            let mut words = vec!["exec".to_owned(), "env".to_owned()];
            for (name, value) in &options.env {
                // Only useful on this computer.
                if name != SESSION_ID_ENV {
                    words.push(quote(&format!("{name}={value}")));
                }
            }
            words.push(quote(shell));
            words.extend(options.args.iter().map(|arg| quote(arg)));
            words.join(" ")
        }
        // The login shell, as `request_shell` would start it.
        None if options.cwd.is_some() => r#"exec "${SHELL:-/bin/sh}" -l"#.to_owned(),
        None => return None,
    };
    let Some(cwd) = &options.cwd else {
        return Some(start);
    };
    // A folder that is gone: `cd` says so and the shell starts in the home folder.
    let cd = format!("cd {}", quote(&cwd.to_string_lossy()));
    Some(sh(&format!("{cd}\n{start}")))
}

/// A running terminal on a server.
struct RemoteSession {
    input: async_mpsc::UnboundedSender<Vec<u8>>,
    size: watch::Sender<PtySize>,
    flow: Arc<FlowControl>,
    channel: Arc<ChannelWriteHalf<Msg>>,
    /// Ends the reader when the server doesn't confirm the closing.
    give_up: Arc<Notify>,
    closing: Arc<AtomicBool>,
    runtime: Handle,
}

impl RemoteSession {
    fn start(
        channel: Channel<Msg>,
        early: Vec<u8>,
        size: PtySize,
        runtime: &Handle,
        callbacks: SessionCallbacks,
    ) -> Result<Self, PtyError> {
        let (reader, writer) = channel.split();
        let writer = Arc::new(writer);
        let flow = Arc::new(FlowControl::new(PTY_FLOW_HIGH_WATERMARK_BYTES));
        let give_up = Arc::new(Notify::new());
        let closing = Arc::new(AtomicBool::new(false));
        let (events, event_rx) = mpsc::channel();
        if !early.is_empty() {
            flow.sent(early.len());
            let _ = events.send(Event::Data(early));
        }

        let (input, mut input_rx) = async_mpsc::unbounded_channel::<Vec<u8>>();
        let input_channel = Arc::clone(&writer);
        let input_task = runtime.spawn(async move {
            while let Some(data) = input_rx.recv().await {
                if input_channel.data_bytes(data).await.is_err() {
                    break;
                }
            }
        });
        let (size, mut size_rx) = watch::channel(size);
        let size_channel = Arc::clone(&writer);
        let size_task = runtime.spawn(async move {
            while size_rx.changed().await.is_ok() {
                let size = *size_rx.borrow_and_update();
                let (cols, rows) = (size.cols().into(), size.rows().into());
                if size_channel.window_change(cols, rows, 0, 0).await.is_err() {
                    break;
                }
            }
        });

        let pump_flow = Arc::clone(&flow);
        spawn_thread("ssh-pump", move || {
            pump(&event_rx, callbacks, || {
                pump_flow.close();
                // They can wait for ever for a connection that is gone.
                input_task.abort();
                size_task.abort();
            });
        })?;
        let reader = Reader {
            channel: reader,
            runtime: runtime.clone(),
            flow: Arc::clone(&flow),
            give_up: Arc::clone(&give_up),
            closing: Arc::clone(&closing),
        };
        spawn_thread("ssh-reader", move || reader.run(&events))?;
        Ok(Self {
            input,
            size,
            flow,
            channel: writer,
            give_up,
            closing,
            runtime: runtime.clone(),
        })
    }
}

impl PtySession for RemoteSession {
    fn write(&self, data: Vec<u8>) -> Result<(), PtyError> {
        self.input.send(data).map_err(|_| PtyError::Closed)
    }

    fn resize(&self, size: PtySize) -> Result<(), PtyError> {
        self.size.send(size).map_err(|_| PtyError::Closed)
    }

    fn ack(&self, bytes: usize) {
        self.flow.ack(bytes);
    }

    /// Closes the channel; the server then hangs up its terminal.
    fn kill(&self) -> Result<(), PtyError> {
        if self.closing.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        self.flow.drain();
        let (channel, give_up) = (Arc::clone(&self.channel), Arc::clone(&self.give_up));
        self.runtime.spawn(async move {
            let _ = timeout(PTY_KILL_GRACE, channel.close()).await;
            sleep(PTY_KILL_GRACE).await;
            give_up.notify_one();
        });
        Ok(())
    }

    fn pid(&self) -> Option<u32> {
        None
    }
}

struct Reader {
    channel: ChannelReadHalf,
    runtime: Handle,
    flow: Arc<FlowControl>,
    give_up: Arc<Notify>,
    closing: Arc<AtomicBool>,
}

impl Reader {
    fn run(mut self, events: &Sender<Event>) {
        let mut exit = None;
        let mut closed = false;
        while !closed && self.flow.wait_for_room() {
            let message = self.runtime.block_on(async {
                tokio::select! {
                    message = self.channel.wait() => message,
                    () = self.give_up.notified() => None,
                }
            });
            match message {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    self.flow.sent(data.len());
                    if events.send(Event::Data(data.to_vec())).is_err() {
                        return;
                    }
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    exit = Some(ended(exit_status, None));
                    // Its last output must not wait for the UI (see the local one).
                    self.flow.drain();
                }
                Some(ChannelMsg::ExitSignal { signal_name, .. }) => {
                    exit = Some(ended(UNKNOWN_EXIT_CODE, Some(signal(signal_name))));
                    self.flow.drain();
                }
                Some(ChannelMsg::Close) => closed = true,
                Some(_) => {}
                None => break,
            }
        }
        let lost = !closed && !self.closing.load(Ordering::SeqCst);
        let exit = exit.unwrap_or(ExitInfo {
            lost,
            ..ended(UNKNOWN_EXIT_CODE, None)
        });
        // The pump may be gone already if the app is shutting down.
        let _ = events.send(Event::Eof);
        let _ = events.send(Event::Exited(exit));
    }
}

pub(crate) fn ended(code: u32, signal: Option<String>) -> ExitInfo {
    ExitInfo {
        code,
        signal,
        lost: false,
        moved: false,
    }
}

fn signal(signal: Sig) -> String {
    match signal {
        Sig::Custom(name) => name,
        known => format!("{known:?}"),
    }
}

pub(crate) fn spawn_thread(
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> Result<(), PtyError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(drop)
        .map_err(spawn_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_shell_needs_no_command() {
        let size = PtySize::new(80, 24).unwrap();
        assert_eq!(command(&SpawnOptions::shell_in(None, size)), None);
    }

    /// Run by the shells that are installed here.
    #[test]
    fn commands_survive_the_shells_of_servers() {
        let script = "printf '%s|' 'it'\\''s' \"\\\\033 $HOME\"\nprintf '%s' \"$X\"";
        let options = SpawnOptions {
            shell: Some("sh".into()),
            args: vec!["-c".into(), script.into()],
            env: vec![
                ("X".into(), r"a 'b' \\ c\".into()),
                (SESSION_ID_ENV.into(), "secret".into()),
            ],
            ..SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap())
        };
        let command = command(&options).unwrap();
        assert!(!command.contains("secret"));
        let mut checked = 0;
        for shell in ["sh", "bash", "zsh", "fish"] {
            let run = std::process::Command::new(shell)
                .args(["-c", &command])
                .env("HOME", "/h")
                .output();
            let Ok(output) = run else { continue };
            let text = String::from_utf8(output.stdout).unwrap();
            assert_eq!(text, r"it's|\033 /h|a 'b' \\ c\", "{shell}");
            checked += 1;
        }
        assert!(checked > 0);
    }

    /// A start folder, run by the shells that are installed here (as login shells
    /// of the server: `$SHELL -c <command>`).
    #[test]
    fn a_shell_starts_in_its_folder_with_every_login_shell() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("it's here");
        std::fs::create_dir(&folder).unwrap();
        let size = PtySize::new(80, 24).unwrap();
        let plain = command(&SpawnOptions::shell_in(Some(folder.clone()), size)).unwrap();
        let program = SpawnOptions {
            shell: Some("sh".into()),
            args: vec!["-c".into(), "pwd".into()],
            ..SpawnOptions::shell_in(Some(folder.clone()), size)
        };
        let program = command(&program).unwrap();
        let mut checked = 0;
        for shell in ["sh", "bash", "zsh", "fish"] {
            // The login shell started by `plain` is `sh` here: it reads `pwd` from stdin.
            let run = |command: &str, input: &[u8]| {
                use std::io::Write;
                let mut child = std::process::Command::new(shell)
                    .args(["-c", command])
                    .env("SHELL", "/bin/sh")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .ok()?;
                child.stdin.take()?.write_all(input).ok()?;
                let output = child.wait_with_output().ok()?;
                Some(String::from_utf8(output.stdout).unwrap())
            };
            let Some(text) = run(&plain, b"pwd\n") else {
                continue;
            };
            let expected = format!("{}\n", folder.canonicalize().unwrap().display());
            assert_eq!(text, expected, "{shell}");
            assert_eq!(run(&program, b"").unwrap(), expected, "{shell}");
            checked += 1;
        }
        assert!(checked > 0);
    }
}
