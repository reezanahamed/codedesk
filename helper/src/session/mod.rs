//! `Session`: one program in its terminal, with or without an app that shows it.
//!
//! Who waits for whom: while an app shows the session, the program is paused when the
//! app is too far behind (`core_pty::FlowControl`). Without an app nothing waits, the
//! [`Ring`] just forgets the oldest output.
//!
//! This file: the program. [`viewer`] and [`sending`]: the app that shows it. [`size`]: the
//! terminal's size. [`state`]: what they share.

mod sending;
mod size;
mod state;
mod viewer;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use core_common::SessionId;
use core_common::limits::HELPER_RING_BUFFER_BYTES;
use core_helper_proto::{Foreground, ProgramExit, SessionInfo, SpawnRequest};
use core_pty::{ExitInfo, LocalPty, PtyBackend, PtyError, SessionCallbacks, SpawnOptions};

use crate::ring::Ring;
use state::{State, Terminal};

/// See the module docs.
pub struct Session {
    id: SessionId,
    started: Instant,
    state: Mutex<State>,
    /// Output, the end, or another app.
    changed: Condvar,
}

impl Session {
    /// Starts the program. Can take long: the folder can be on a dead network drive.
    pub fn start(request: SpawnRequest) -> Result<Arc<Self>, PtyError> {
        let size = size::checked(request.size)?;
        let now = Instant::now();
        let session = Arc::new(Self {
            id: request.session,
            started: now,
            state: Mutex::new(State {
                terminal: Terminal::Starting,
                ring: Ring::new(HELPER_RING_BUFFER_BYTES),
                released: 0,
                last_output: now,
                unwanted: false,
                size,
                viewer: None,
                viewers: 0,
            }),
            changed: Condvar::new(),
        });
        let options = SpawnOptions {
            shell: request.shell,
            args: request.args,
            cwd: request.cwd.map(PathBuf::from),
            env: request.env,
            size,
        };
        let output: Weak<Self> = Arc::downgrade(&session);
        let exit = Arc::clone(&session);
        let callbacks = SessionCallbacks {
            on_output: Box::new(move |data| {
                if let Some(session) = output.upgrade() {
                    session.output(&data);
                }
            }),
            on_exit: Box::new(move |info| exit.ended(info)),
        };
        let pty = LocalPty.spawn(options, callbacks)?;
        let mut state = session.lock();
        // It can have ended already.
        if matches!(state.terminal, Terminal::Starting) {
            state.terminal = Terminal::Running(Arc::from(pty));
            // Output may have come before.
            state.release_without_viewer();
        }
        drop(state);
        Ok(session)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Every change is complete after one or two assignments that can't panic.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn output(&self, data: &[u8]) {
        let mut state = self.lock();
        let needed = state.viewer.as_ref().map(|viewer| viewer.next_seq);
        state.ring.push(data, needed);
        state.last_output = Instant::now();
        state.release_without_viewer();
        drop(state);
        self.changed.notify_all();
    }

    fn ended(&self, info: ExitInfo) {
        let exit = ProgramExit {
            code: info.code,
            signal: info.signal,
        };
        let ended = Terminal::Ended(exit, Instant::now());
        let terminal = std::mem::replace(&mut self.lock().terminal, ended);
        self.changed.notify_all();
        // Closes the terminal. Not under the lock.
        drop(terminal);
    }

    /// Keyboard input.
    pub fn input(&self, data: Vec<u8>) -> Result<(), PtyError> {
        let pty = self.lock().running();
        pty.ok_or(PtyError::Closed)?.write(data)
    }

    /// Ends the program, if it still runs; nobody wants to hear about its end later.
    pub fn kill(&self) -> Result<(), PtyError> {
        let pty = self.lock().running();
        if let Some(pty) = pty {
            pty.kill()?;
        }
        self.lock().unwanted = true;
        Ok(())
    }

    /// Can it be forgotten? Yes if it has ended and nobody will come for the rest.
    pub fn is_finished(&self, now: Instant, keep: Duration) -> bool {
        let state = self.lock();
        let Terminal::Ended(_, ended) = &state.terminal else {
            return false;
        };
        let old = now.saturating_duration_since(*ended) >= keep;
        state.viewer.is_none() && (state.unwanted || old)
    }

    /// For the list of running sessions; `None` if it has ended or is ending.
    pub fn info(&self) -> Option<SessionInfo> {
        // Reads /proc: not under the lock.
        let foreground = self.foreground();
        let pid = self.lock().running()?.pid();
        let cwd = pid.and_then(folder_of);
        let state = self.lock();
        if state.unwanted || state.exit().is_some() {
            return None;
        }
        Some(SessionInfo {
            session: self.id,
            cwd,
            foreground,
            running_ms: millis(self.started.elapsed()),
            quiet_ms: millis(state.last_output.elapsed()),
            attached: state.viewer.is_some(),
        })
    }

    fn foreground(&self) -> Option<Foreground> {
        let pty = self.lock().running()?;
        let process = pty.foreground()?;
        Some(Foreground {
            name: process.name,
            is_shell: process.is_shell,
        })
    }
}

fn folder_of(pid: u32) -> Option<String> {
    let folder = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    Some(folder.to_string_lossy().into_owned())
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
