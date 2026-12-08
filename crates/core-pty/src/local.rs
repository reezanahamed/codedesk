//! `LocalPty`: terminal sessions on this computer, using `portable-pty`.
//!
//! Each session runs four small threads:
//! - **reader**: blocking reads from the PTY (pauses when the UI is behind),
//! - **waiter**: waits for the program to end (this also reaps it — no zombies),
//! - **pump**: batches output and reports the exit after the last output,
//! - **writer**: writes keyboard input, so a slow program never blocks the caller.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use core_common::limits::{PTY_COLORTERM, PTY_FLOW_HIGH_WATERMARK_BYTES, PTY_TERM};
use portable_pty::{Child, CommandBuilder, MasterPty, native_pty_system};

use crate::backend::{PtyBackend, PtySession, SessionCallbacks};
use crate::closing::{self, ForegroundGroup};
use crate::env;
use crate::error::PtyError;
use crate::flow::FlowControl;
use crate::foreground::{self, ForegroundProcess};
use crate::processes::{self, ProcessHandle};
use crate::session_threads::{Event, UNKNOWN_EXIT_CODE, pump, read_loop, write_loop};
use crate::terminal_io::{HangUp, TerminalIo};
use crate::types::{ExitInfo, PtySize, SpawnOptions};

/// Starts sessions on this computer.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalPty;

impl PtyBackend for LocalPty {
    fn spawn(
        &self,
        options: SpawnOptions,
        callbacks: SessionCallbacks,
    ) -> Result<Box<dyn PtySession>, PtyError> {
        start(options, callbacks, Hooks::REAL).map(|session| Box::new(session) as _)
    }
}

/// How the session's program is asked to end (tests use one that is refused).
type HangUpProgram = fn(&ProcessHandle) -> Result<(), PtyError>;

/// Starts a named thread (tests use one that fails).
type SpawnThread = fn(&str, Box<dyn FnOnce() + Send>) -> Result<(), PtyError>;

/// What tests can replace in [`start`].
#[derive(Clone, Copy)]
struct Hooks {
    hang_up_program: HangUpProgram,
    spawn_thread: SpawnThread,
}

impl Hooks {
    const REAL: Self = Self {
        hang_up_program: ProcessHandle::hang_up,
        spawn_thread: |name, body| spawn_thread(name, body),
    };
}

/// The program that could not get its threads: ended and reaped here, nobody else
/// would (a hidden shell, then a zombie).
fn end_now(mut child: Box<dyn Child + Send + Sync>) {
    if let Err(error) = child.kill() {
        tracing::debug!(%error, "the program had already ended");
    }
    if let Err(error) = child.wait() {
        tracing::debug!(%error, "couldn't reap the program");
    }
}

fn start(
    options: SpawnOptions,
    callbacks: SessionCallbacks,
    hooks: Hooks,
) -> Result<LocalSession, PtyError> {
    let spawn_error = |error: &dyn std::fmt::Display| PtyError::Spawn(error.to_string());
    let pair = native_pty_system()
        .openpty(to_portable_size(options.size))
        .map_err(|e| spawn_error(&e))?;
    let TerminalIo {
        reader,
        writer,
        hang_up,
    } = TerminalIo::open(pair.master.as_ref())?;
    let hang_up = Arc::new(hang_up);
    let command = build_command(&options);
    let started_with = started_program(&options, &command);
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| spawn_error(&e))?;
    // Only the child may keep the terminal's "slave" side open; otherwise the
    // reader would never see the end of output after the program exits.
    drop(pair.slave);

    let pid = child.process_id();
    let program = pid.map(ProcessHandle::of_child).map(Arc::new);
    let flow = Arc::new(FlowControl::new(PTY_FLOW_HIGH_WATERMARK_BYTES));
    let exited = Arc::new(AtomicBool::new(false));
    let (event_tx, event_rx) = mpsc::channel();
    let (write_tx, write_rx) = mpsc::channel::<Vec<u8>>();
    let close_tx = event_tx.clone();

    // The waiter first: from then on it reaps the program, whatever fails later.
    // The child comes through a channel, so a waiter that can't start gives it back.
    let (child_tx, child_rx) = mpsc::channel::<Box<dyn Child + Send + Sync>>();
    let waiter_exited = Arc::clone(&exited);
    let waiter_flow = Arc::clone(&flow);
    let waiter_tx = event_tx.clone();
    let waiter = Box::new(move || {
        let Ok(child) = child_rx.recv() else {
            return;
        };
        let info = wait_for(child);
        waiter_exited.store(true, Ordering::SeqCst);
        // Its last output waits in the terminal; the UI may be behind for longer than
        // the pump waits for the end of output after an exit.
        waiter_flow.drain();
        // The pump may be gone already if the app is shutting down.
        let _ = waiter_tx.send(Event::Exited(info));
    });
    if let Err(error) = (hooks.spawn_thread)("pty-waiter", waiter) {
        end_now(child);
        return Err(error);
    }
    let mut killer = child.clone_killer();
    // Fails only if the waiter is gone, which it can't be before it got the child.
    let _ = child_tx.send(child);

    let reader_flow = Arc::clone(&flow);
    let reader = Box::new(move || read_loop(reader, &reader_flow, &event_tx));
    let pump_flow = Arc::clone(&flow);
    let pump_hang_up = Arc::clone(&hang_up);
    // Last: nothing may fail after it, or a session that never started would report
    // an exit.
    let pump = Box::new(move || {
        pump(&event_rx, callbacks, || {
            pump_flow.close();
            pump_hang_up.close();
        });
    });
    let started = (hooks.spawn_thread)("pty-reader", reader)
        .and_then(|()| {
            (hooks.spawn_thread)(
                "pty-writer",
                Box::new(move || write_loop(writer, &write_rx)),
            )
        })
        .and_then(|()| (hooks.spawn_thread)("pty-pump", pump));
    if let Err(error) = started {
        // The waiter reaps it.
        if let Err(kill_error) = killer.kill() {
            tracing::debug!(%kill_error, "the program had already ended");
        }
        return Err(error);
    }

    tracing::info!(?pid, "terminal session started");
    Ok(LocalSession {
        master: Mutex::new(Some(pair.master)),
        input: Mutex::new(Some(write_tx)),
        events: Mutex::new(close_tx),
        flow,
        hang_up,
        exited,
        closing: AtomicBool::new(false),
        pid,
        program,
        hang_up_program: hooks.hang_up_program,
        started_with,
    })
}

/// Waits for the program to end (this also reaps it).
fn wait_for(mut child: Box<dyn Child + Send + Sync>) -> ExitInfo {
    match child.wait() {
        Ok(status) => ExitInfo {
            code: status.exit_code(),
            signal: status.signal().map(str::to_owned),
            lost: false,
            moved: false,
        },
        Err(error) => {
            tracing::warn!(%error, "couldn't read the exit status of a terminal program");
            ExitInfo {
                code: UNKNOWN_EXIT_CODE,
                signal: None,
                lost: false,
                moved: false,
            }
        }
    }
}

/// A running local session (see the module docs for its threads).
struct LocalSession {
    /// `None` once the terminal was taken away from its program.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    /// `None` then too: the writer thread holds the terminal until this is dropped.
    input: Mutex<Option<Sender<Vec<u8>>>>,
    events: Mutex<Sender<Event>>,
    flow: Arc<FlowControl>,
    hang_up: Arc<HangUp>,
    exited: Arc<AtomicBool>,
    /// `kill` was called; the rest happens in the `pty-kill` thread.
    closing: AtomicBool,
    pid: Option<u32>,
    program: Option<Arc<ProcessHandle>>,
    hang_up_program: HangUpProgram,
    /// Path or name of the program the session was started with.
    started_with: String,
}

impl PtySession for LocalSession {
    fn write(&self, data: Vec<u8>) -> Result<(), PtyError> {
        self.input
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .ok_or(PtyError::Closed)?
            .send(data)
            .map_err(|_| PtyError::Closed)
    }

    fn resize(&self, size: PtySize) -> Result<(), PtyError> {
        self.master
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .ok_or(PtyError::Closed)?
            .resize(to_portable_size(size))
            .map_err(|e| PtyError::Io(e.to_string()))
    }

    fn ack(&self, bytes: usize) {
        self.flow.ack(bytes);
    }

    fn kill(&self) -> Result<(), PtyError> {
        let (Some(pid), Some(program)) = (self.pid, &self.program) else {
            return Err(PtyError::Io("the program has no process id".into()));
        };
        if self.exited.load(Ordering::SeqCst) || self.closing.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let foreground = ForegroundGroup::find(self.foreground_group(), pid);
        self.send_event(Event::Closing);
        // Keep reading even if the UI is behind: programs may print while they end.
        self.flow.drain();
        if let Some(foreground) = &foreground {
            foreground.hang_up();
        }
        if let Err(error) = (self.hang_up_program)(program) {
            // `exec sudo -i`: a root program can't be signalled by us. The kernel
            // can: it hangs up the program when its terminal goes away.
            tracing::info!(%error, pid, "closing the terminal instead of signalling");
            self.take_terminal_away();
        }

        let program = Arc::clone(program);
        let exited = Arc::clone(&self.exited);
        let events = self.event_sender();
        let finishing = spawn_thread("pty-kill", move || {
            closing::finish(&program, &exited, foreground.as_ref());
            // The pump may be gone already if the app is shutting down.
            let _ = events.send(Event::Closed);
        });
        if finishing.is_err() {
            self.send_event(Event::Closed);
        }
        finishing
    }

    fn pid(&self) -> Option<u32> {
        self.pid
    }

    fn foreground(&self) -> Option<ForegroundProcess> {
        if self.exited.load(Ordering::SeqCst) {
            return None;
        }
        let leader = self.foreground_group()?;
        let pid = if processes::is_running(leader) {
            leader
        } else {
            // The first program of a pipeline can end long before the others.
            processes::first_member(leader, self.pid?)?
        };
        let name = foreground::process_name(pid)?;
        let is_shell = Some(pid) == self.pid
            && (foreground::is_shell_name(&name, &self.started_with)
                || foreground::is_starting(pid));
        Some(ForegroundProcess {
            pid: Some(pid),
            name,
            is_shell,
        })
    }
}

impl LocalSession {
    fn event_sender(&self) -> Sender<Event> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn send_event(&self, event: Event) {
        // The pump is gone once the session has ended: nothing to tell.
        let _ = self.event_sender().send(event);
    }

    /// Close every handle to our side of the terminal.
    fn take_terminal_away(&self) {
        self.flow.close();
        self.hang_up.close();
        self.input
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        self.master
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    /// Leader of the terminal's foreground process group (`tcgetpgrp`).
    #[cfg(unix)]
    fn foreground_group(&self) -> Option<u32> {
        let master = self.master.lock().unwrap_or_else(PoisonError::into_inner);
        master
            .as_ref()?
            .process_group_leader()
            .and_then(|pid| u32::try_from(pid).ok())
    }

    #[cfg(not(unix))]
    fn foreground_group(&self) -> Option<u32> {
        None
    }
}

/// The program `command` starts (a path or a name).
fn started_program(options: &SpawnOptions, command: &CommandBuilder) -> String {
    options.shell.clone().unwrap_or_else(|| command.get_shell())
}

/// The command to run, with our terminal environment (tech-spec §5 core-pty).
fn build_command(options: &SpawnOptions) -> CommandBuilder {
    let mut command = match &options.shell {
        // portable-pty starts `$SHELL` (or the passwd shell) as a login shell, so
        // `~/.profile` PATH entries (e.g. `~/.local/bin/claude`) are found even
        // when the app was started from the desktop menu.
        None => CommandBuilder::new_default_prog(),
        Some(shell) => {
            let mut command = CommandBuilder::new(shell);
            command.args(&options.args);
            command
        }
    };
    for name in env::names_to_remove(std::env::vars_os().map(|(name, _)| name)) {
        command.env_remove(name);
    }
    command.env("TERM", PTY_TERM);
    command.env("COLORTERM", PTY_COLORTERM);
    for (key, value) in &options.env {
        command.env(key, value);
    }
    command.cwd(resolve_cwd(options.cwd.as_deref()));
    command
}

/// The start folder: the requested one if it is a folder, else home, else `/`.
fn resolve_cwd(cwd: Option<&Path>) -> PathBuf {
    cwd.filter(|path| path.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn to_portable_size(size: PtySize) -> portable_pty::PtySize {
    portable_pty::PtySize {
        rows: size.rows(),
        cols: size.cols(),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn spawn_thread(name: &str, body: impl FnOnce() + Send + 'static) -> Result<(), PtyError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .map(|_| ())
        .map_err(|e| PtyError::Spawn(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwd_falls_back_to_home_for_missing_folders() {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap();
        assert_eq!(resolve_cwd(None), home);
        assert_eq!(resolve_cwd(Some(Path::new("/no/such/folder/xyz"))), home);
        assert_eq!(resolve_cwd(Some(Path::new("/tmp"))), PathBuf::from("/tmp"));
    }

    #[test]
    fn command_sets_terminal_env_and_drops_inherited_terminal_vars() {
        let size = PtySize::new(80, 24).unwrap();
        let mut options = SpawnOptions::shell_in(None, size);
        options.env.push(("EXTRA".into(), "1".into()));
        let command = build_command(&options);
        assert_eq!(command.get_env("TERM").unwrap(), PTY_TERM);
        assert_eq!(command.get_env("COLORTERM").unwrap(), PTY_COLORTERM);
        assert_eq!(command.get_env("EXTRA").unwrap(), "1");
        for name in env::REMOVED_ENV_VARS {
            assert!(command.get_env(name).is_none(), "{name} should be removed");
        }
    }

    /// Stands in for a root program (`exec sudo -i`), which tests can't start.
    #[cfg(unix)]
    #[test]
    fn a_program_that_may_not_be_signalled_loses_its_terminal() {
        let (exit_tx, exit) = mpsc::channel();
        let options = SpawnOptions {
            shell: Some("sleep".into()),
            args: vec!["30".into()],
            ..SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap())
        };
        let callbacks = SessionCallbacks {
            on_output: Box::new(|_| {}),
            on_exit: Box::new(move |info| exit_tx.send(info).unwrap()),
        };
        let refused: HangUpProgram = |_| Err(PtyError::Io("not permitted".into()));
        let hooks = Hooks {
            hang_up_program: refused,
            ..Hooks::REAL
        };
        let session = start(options, callbacks, hooks).unwrap();
        // Let `sleep` really start: the terminal becomes its own before that.
        thread::sleep(std::time::Duration::from_millis(200));
        session.kill().unwrap();
        let info = exit
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        // The kernel's hang-up, not our force-kill.
        assert_eq!(info.signal.as_deref(), Some("Hangup"));
    }

    /// A thread that can't start after the program has: the program must not stay
    /// behind, neither running (a hidden shell) nor as a zombie.
    #[cfg(unix)]
    #[test]
    fn a_failed_start_leaves_no_program_behind() {
        for failing in ["pty-waiter", "pty-reader", "pty-pump"] {
            let dir = tempfile::tempdir().unwrap();
            let pid_file = dir.path().join("pid");
            let options = SpawnOptions {
                shell: Some("sh".into()),
                args: vec![
                    "-c".into(),
                    format!("echo $$ > '{}'; exec sleep 30", pid_file.display()),
                ],
                ..SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap())
            };
            let callbacks = SessionCallbacks {
                on_output: Box::new(|_| {}),
                on_exit: Box::new(|_| panic!("a session that never started reported an exit")),
            };
            thread_local! { static FAILING: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") }; }
            FAILING.with(|cell| cell.set(failing));
            let hooks = Hooks {
                spawn_thread: |name, body| {
                    if FAILING.with(std::cell::Cell::get) == name {
                        // Time for the program to say who it is.
                        thread::sleep(std::time::Duration::from_millis(300));
                        return Err(PtyError::Spawn("no more threads".into()));
                    }
                    spawn_thread(name, body)
                },
                ..Hooks::REAL
            };
            assert!(start(options, callbacks, hooks).is_err(), "{failing}");
            let pid = std::fs::read_to_string(&pid_file).unwrap();
            let proc_dir = PathBuf::from(format!("/proc/{}", pid.trim()));
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while proc_dir.exists() {
                assert!(std::time::Instant::now() < until, "{failing}: still there");
                thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn default_shell_is_the_users_login_shell() {
        let size = PtySize::new(80, 24).unwrap();
        assert!(build_command(&SpawnOptions::shell_in(None, size)).is_default_prog());
    }
}
