//! `Link`: the conversation with the helper of one connection. It outlives the SSH
//! connection: after a reconnect all its sessions are shown again.
//!
//! One channel for all sessions: servers allow only a few. It is always read, so that
//! one busy terminal doesn't stop the others; the helper pauses programs the app can't
//! keep up with.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_common::SessionId;
use core_common::limits::{HELPER_HELLO_TIMEOUT, SSH_COMMAND_TIMEOUT};
use core_helper_proto::{
    ClientMessage, PROTOCOL_VERSION, ProblemKind, ServerMessage, SessionInfo, read_message,
    skip_to_magic, write_message,
};
use core_pty::{ExitInfo, PtyError, UNKNOWN_EXIT_CODE};
use russh::ChannelWriteHalf;
use russh::client::Msg;
use tokio::runtime::Handle;
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::time::timeout;

use super::channel::ChannelReader;
use super::install::{self, HelperBinary, HelperPolicy, Installed, PROGRAM};
use super::session::{After, Session};
use super::{BIN_DIR_SH, HOME_DIR_SH, HelperState, RunningSession};
use crate::connection::Connection;
use crate::error::SshError;
use crate::exec::{Output, accepted, error_reason, sh};
use crate::prompt::Prompter;
use crate::remote_pty::{ended, spawn_thread};

/// Ends the helpers that run from this user's `~/.aterm` and deletes the
/// folder. The daemon runs from its real path (`current_exe`), so processes
/// are found by `/proc/<pid>/exe` against the folder's real path: right also
/// when `$HOME` goes through a link (review v0.6.0 #5). `case` compares text,
/// so no character in the path is special. Other users' processes can't be
/// read and are skipped. A link at `~/.aterm` is removed, never what it points to.
/// Exits with [`NOTHING_REMOVED`] when it stopped before ending anything.
fn remove_script() -> String {
    format!(
        r#"
[ -n "$HOME" ] || {{ echo "HOME is not set" >&2; exit {NOTHING_REMOVED}; }}
if dir=$(cd {BIN_DIR_SH} 2>/dev/null && pwd -P); then
  for exe in /proc/[0-9]*/exe; do
    target=$(readlink "$exe" 2>/dev/null) || continue
    case "$target" in
      "$dir"/aterm-helper*) pid=${{exe#/proc/}}; kill "${{pid%/exe}}" 2>/dev/null ;;
    esac
  done
fi
rm -rf {HOME_DIR_SH}
"#
    )
}

/// Exit code of [`remove_script`] when no helper was ended.
const NOTHING_REMOVED: u32 = 3;

fn failed(output: &Output) -> SshError {
    let reason = error_reason(&output.stderr).unwrap_or("the server gave no reason");
    SshError::Helper(format!("couldn't remove the helper: {reason}"))
}

/// How the terminals of a removed helper ended (shown in the tab).
const REMOVED_SIGNAL: &str = "Hangup";

#[derive(Default)]
pub(crate) struct Link {
    state: Mutex<State>,
    /// The helper has hung up, maybe without the connection.
    broken: Notify,
}

#[derive(Default)]
struct State {
    helper: HelperState,
    /// Counts the channels: an old one has nothing to say any more.
    channels: u64,
    /// Where messages go; `None` without a channel.
    out: Option<mpsc::UnboundedSender<Vec<u8>>>,
    sessions: HashMap<SessionId, Arc<Session>>,
    /// Who waits for a list, in the order they asked.
    lists: VecDeque<oneshot::Sender<Vec<SessionInfo>>>,
    /// The connection is a new one: a missing session was lost with the old one.
    reconnected: bool,
}

impl Link {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Every change is a few plain assignments.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn helper(&self) -> HelperState {
        self.lock().helper.clone()
    }

    /// The user wants to be asked again.
    pub(crate) fn reconsider(&self) {
        let mut state = self.lock();
        if state.helper != HelperState::Active {
            state.helper = HelperState::Unknown;
        }
    }

    /// Takes the helper off the server: its daemon ends (and with it every
    /// program it keeps), `~/.aterm` is deleted, and this connection won't
    /// install it again. Terminals shown here end, too.
    pub(crate) async fn remove(&self, connection: &Connection) -> Result<(), SshError> {
        let (before, shown): (HelperState, Vec<Arc<Session>>) = {
            let mut state = self.lock();
            // Declined before the daemon ends: its hang-up must not reopen it.
            let before = std::mem::replace(&mut state.helper, HelperState::Declined);
            (
                before,
                state.sessions.drain().map(|(_, session)| session).collect(),
            )
        };
        let output = match connection.run(&remove_script()).await {
            Ok(output) if output.status == Some(NOTHING_REMOVED) => Err(failed(&output)),
            Ok(output) => Ok(output),
            Err(error) => Err(error),
        };
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                // Nothing was ended (or nobody knows): nothing changes, the
                // terminals stay and come back like after any break (#4).
                let mut state = self.lock();
                state.helper = before;
                for session in shown {
                    state.sessions.insert(session.id, session);
                }
                return Err(error);
            }
        };
        for session in shown {
            session.finish(ExitInfo {
                code: UNKNOWN_EXIT_CODE,
                signal: Some(REMOVED_SIGNAL.to_owned()),
                lost: false,
                moved: false,
            });
        }
        if output.succeeded() {
            Ok(())
        } else {
            Err(failed(&output))
        }
    }

    /// Is there a way to the helper? Also `true` if nobody needs one.
    pub(crate) fn is_open(&self) -> bool {
        let state = self.lock();
        state.out.is_some() || state.helper != HelperState::Active
    }

    /// Waits until the helper hangs up.
    pub(crate) async fn broken(&self) {
        self.broken.notified().await;
    }

    /// Installs (if allowed) and starts the helper, and shows the sessions again. An
    /// error: the connection is in trouble, or there are sessions and no way to them.
    pub(crate) async fn set_up(
        self: &Arc<Self>,
        connection: &Connection,
        prompter: &dyn Prompter,
        policy: HelperPolicy,
        binaries: &[HelperBinary],
    ) -> Result<(), SshError> {
        let (before, needed) = {
            let state = self.lock();
            (state.helper.clone(), !state.sessions.is_empty())
        };
        let agreed = needed || before == HelperState::Active;
        let refused = before == HelperState::Declined || policy == HelperPolicy::Never;
        let now = if refused && !needed {
            HelperState::Declined
        } else {
            match install::ensure(connection, prompter, policy, agreed, binaries).await? {
                Installed::Declined => HelperState::Declined,
                Installed::No(message) => HelperState::Unavailable { message },
                Installed::Yes => match self.open(connection, true).await {
                    Ok(()) => HelperState::Active,
                    Err(message) => {
                        tracing::warn!(%message, "aterm-helper doesn't start");
                        HelperState::Unavailable { message }
                    }
                },
            }
        };
        if let (true, HelperState::Unavailable { message }) = (needed, &now) {
            return Err(SshError::Helper(message.clone()));
        }
        self.lock().helper = now;
        Ok(())
    }

    /// Starts `aterm-helper attach` and shows all sessions again.
    pub(crate) async fn open(
        self: &Arc<Self>,
        connection: &Connection,
        reconnected: bool,
    ) -> Result<(), String> {
        let opening = self.start_channel(connection, reconnected);
        let opened = timeout(HELPER_HELLO_TIMEOUT, opening).await;
        opened.map_err(|_| "the helper doesn't answer".to_owned())?
    }

    async fn start_channel(
        self: &Arc<Self>,
        connection: &Connection,
        reconnected: bool,
    ) -> Result<(), String> {
        let text = |error: SshError| error.to_string();
        let mut channel = connection.open_channel().await.map_err(text)?;
        let command = sh(&format!("exec {PROGRAM} attach"));
        let mut early = Vec::new();
        let started = channel.exec(true, command).await;
        started.map_err(|error| error.to_string())?;
        accepted(&mut channel, &mut early, "the helper")
            .await
            .map_err(text)?;
        let (reader, writer) = channel.split();
        let reader = ChannelReader::new(reader, Handle::current(), early);
        let (out, messages) = mpsc::unbounded_channel();
        // Ends when `out` is dropped; then the channel is closed.
        tokio::spawn(send_all(writer, messages));
        let number = {
            let mut state = self.lock();
            state.channels += 1;
            state.out = None;
            state.channels
        };
        let hello = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
        };
        send_to(&out, &hello);
        let (greeted, greeting) = oneshot::channel();
        let link = Arc::downgrade(self);
        spawn_thread("helper-reader", move || {
            let mut reader = reader;
            let greeting = read_hello(&mut reader);
            let welcome = greeting.is_ok();
            if greeted.send(greeting).is_err() || !welcome {
                return;
            }
            while let Ok(Some(message)) = read_message(&mut reader)
                && let Some(link) = link.upgrade()
            {
                link.handle(number, message);
            }
            if let Some(link) = link.upgrade() {
                link.hung_up(number);
            }
        })
        .map_err(|error| error.to_string())?;
        greeting
            .await
            .map_err(|_| "the helper has ended".to_owned())??;

        let mut state = self.lock();
        for session in state.sessions.values() {
            send_to(&out, &session.attach_message());
        }
        state.reconnected = reconnected;
        state.out = Some(out);
        Ok(())
    }

    /// `false`: there is no connection.
    pub(super) fn send(&self, message: &ClientMessage) -> bool {
        let state = self.lock();
        state.out.as_ref().is_some_and(|out| send_to(out, message))
    }

    pub(super) fn add(&self, session: Arc<Session>) {
        self.lock().sessions.insert(session.id, session);
    }

    pub(super) fn forget(&self, id: SessionId) {
        self.lock().sessions.remove(&id);
    }

    /// Programs that aren't shown here.
    pub(crate) async fn list(&self) -> Result<Vec<RunningSession>, SshError> {
        let (answer, answered) = oneshot::channel();
        {
            let mut state = self.lock();
            let asked = state
                .out
                .as_ref()
                .is_some_and(|out| send_to(out, &ClientMessage::List));
            if !asked {
                return Err(SshError::NotConnected);
            }
            state.lists.push_back(answer);
        }
        let list = timeout(SSH_COMMAND_TIMEOUT, answered).await;
        let list = list.ok().and_then(Result::ok);
        let list = list.ok_or(SshError::NotConnected)?;
        let state = self.lock();
        let others = list
            .into_iter()
            .filter(|info| !state.sessions.contains_key(&info.session));
        Ok(others.map(RunningSession::from).collect())
    }

    /// Ends a program that isn't shown here.
    pub(crate) fn stop(&self, session: SessionId) -> Result<(), SshError> {
        let sent = self.send(&ClientMessage::Kill { session });
        sent.then_some(()).ok_or(SshError::NotConnected)
    }

    fn handle(&self, channel: u64, message: ServerMessage) {
        let id = match &message {
            ServerMessage::Sessions(_) | ServerMessage::Hello { .. } => None,
            ServerMessage::Problem { session, .. } => *session,
            ServerMessage::Spawned { session }
            | ServerMessage::Attached { session, .. }
            | ServerMessage::Detached { session }
            | ServerMessage::Output { session, .. }
            | ServerMessage::Exit { session, .. }
            | ServerMessage::ProcessInfo { session, .. } => Some(*session),
        };
        let mut state = self.lock();
        if state.channels != channel {
            return;
        }
        if let ServerMessage::Sessions(list) = message {
            if let Some(waiting) = state.lists.pop_front() {
                // It can have given up.
                let _ = waiting.send(list);
            }
            return;
        }
        let reconnected = state.reconnected;
        let session = id.and_then(|id| state.sessions.get(&id).cloned());
        drop(state);
        let Some(session) = session else { return };
        match message {
            ServerMessage::Spawned { .. } => {
                session.answer(Ok(()));
            }
            ServerMessage::Problem { kind, message, .. } => {
                let error = match kind {
                    ProblemKind::NotFound => PtyError::NotFound(session.id),
                    _ => PtyError::Spawn(message),
                };
                if !session.answer(Err(error)) && session.is_attaching() {
                    // The server was restarted, or only its daemon.
                    self.forget(session.id);
                    session.finish(ExitInfo {
                        lost: reconnected,
                        ..ended(UNKNOWN_EXIT_CODE, None)
                    });
                }
            }
            message => {
                if let After::Forget { on_server } = session.handle(message) {
                    self.forget(session.id);
                    if on_server {
                        let session = session.id;
                        self.send(&ClientMessage::Kill { session });
                    }
                }
            }
        }
    }

    fn hung_up(&self, channel: u64) {
        let mut state = self.lock();
        if state.channels != channel {
            return;
        }
        state.out = None;
        state.lists.clear();
        let starting: Vec<_> = state
            .sessions
            .values()
            .filter(|session| session.is_waiting())
            .cloned()
            .collect();
        drop(state);
        for session in starting {
            session.answer(Err(PtyError::Spawn("the connection ended".into())));
        }
        self.broken.notify_one();
    }
}

fn read_hello(reader: &mut ChannelReader) -> Result<(), String> {
    let hello = match skip_to_magic(reader) {
        Ok(()) => read_message(reader).map_err(|error| error.to_string())?,
        // It says why on its error output, e.g. "Permission denied".
        Err(error) => return Err(reader.last_error().unwrap_or_else(|| error.to_string())),
    };
    match hello {
        Some(ServerMessage::Hello { protocol, version }) if protocol == PROTOCOL_VERSION => {
            tracing::info!(%version, "connected to aterm-helper");
            Ok(())
        }
        _ => Err("the helper on the server speaks another language".into()),
    }
}

fn send_to(out: &mpsc::UnboundedSender<Vec<u8>>, message: &ClientMessage) -> bool {
    let mut bytes = Vec::new();
    match write_message(&mut bytes, message) {
        Ok(()) => out.send(bytes).is_ok(),
        Err(error) => {
            tracing::warn!(%error, "a message for aterm-helper couldn't be written");
            false
        }
    }
}

async fn send_all(channel: ChannelWriteHalf<Msg>, mut messages: mpsc::UnboundedReceiver<Vec<u8>>) {
    while let Some(bytes) = messages.recv().await {
        if channel.data_bytes(bytes).await.is_err() {
            return;
        }
    }
    // Fails only if it is closed already.
    let _ = channel.close().await;
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Without `HOME` nothing is ended: the app keeps the terminals (review 12.11b #1).
    #[test]
    fn the_remove_script_says_when_it_ended_nothing() {
        let status = std::process::Command::new("sh")
            .args(["-c", &remove_script()])
            .env("HOME", "")
            .status()
            .unwrap();
        assert_eq!(status.code(), i32::try_from(NOTHING_REMOVED).ok());
    }

    #[test]
    fn the_scripts_use_one_folder() {
        assert!(remove_script().contains(r#"cd "$HOME/.aterm/bin""#));
        assert!(remove_script().contains(r#"rm -rf "$HOME/.aterm""#));
        assert!(PROGRAM.starts_with(r#""$HOME"/.aterm/bin/aterm-helper-"#));
    }
}
