//! `HelperPty`: terminals on a server that outlive the connection.

use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};

use core_common::SessionId;
use core_common::limits::{SESSION_ID_ENV, SSH_TERMINAL_START_TIMEOUT};
use core_helper_proto::{ClientMessage, SpawnRequest};
use core_pty::{PtyBackend, PtyError, PtySession, SessionCallbacks, SpawnOptions, pump};
use tokio::runtime::Handle;

use super::link::Link;
use super::session::{Session, Shown, wire};
use crate::remote_pty::spawn_thread;

/// `true`: the output from here on is a replay of old output, until `false`. Called
/// between the calls of `on_output`, in order.
pub type ReplaySink = Arc<dyn Fn(bool) + Send + Sync>;

/// What [`HelperPty::spawn`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// Start a program.
    New,
    /// Show one that is running; only the size of the options counts.
    Running,
}

/// Starts or shows one terminal.
pub struct HelperPty {
    pub(crate) link: Arc<Link>,
    pub(crate) runtime: Handle,
    pub(crate) session: SessionId,
    pub(crate) wanted: Wanted,
    pub(crate) on_replay: ReplaySink,
}

impl fmt::Debug for HelperPty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HelperPty")
            .field("session", &self.session)
            .field("wanted", &self.wanted)
            .finish_non_exhaustive()
    }
}

impl PtyBackend for HelperPty {
    /// Waits for the server: call it on a thread that may block, never in a task.
    fn spawn(
        &self,
        options: SpawnOptions,
        callbacks: SessionCallbacks,
    ) -> Result<Box<dyn PtySession>, PtyError> {
        let (events, event_rx) = mpsc::channel();
        let session = Arc::new(Session::new(
            self.session,
            &self.link,
            self.runtime.clone(),
            options.size,
            self.wanted == Wanted::New,
            events,
            Arc::clone(&self.on_replay),
        ));
        self.link.add(Arc::clone(&session));
        let started = self.start(&session, options);
        // Only now: without a terminal nothing must be reported.
        if let Err(error) = started
            .and_then(|()| spawn_thread("ssh-pump", move || pump(&event_rx, callbacks, || {})))
        {
            self.link.forget(self.session);
            return Err(error);
        }
        Ok(Box::new(Shown(session)))
    }
}

impl HelperPty {
    fn start(&self, session: &Arc<Session>, options: SpawnOptions) -> Result<(), PtyError> {
        if self.wanted == Wanted::New {
            let request = SpawnRequest {
                session: self.session,
                cwd: options.cwd.map(|cwd| cwd.to_string_lossy().into_owned()),
                shell: options.shell,
                args: options.args,
                // The id is only useful on this computer.
                env: options
                    .env
                    .into_iter()
                    .filter(|(name, _)| name != SESSION_ID_ENV)
                    .collect(),
                size: wire(options.size),
            };
            let started = self.ask(session, &ClientMessage::Spawn(request));
            if started.is_err() {
                // It may start later; nobody would know of it.
                self.link.send(&ClientMessage::Kill {
                    session: self.session,
                });
            }
            started?;
        }
        self.ask(session, &session.attach_message())
    }

    fn ask(&self, session: &Session, message: &ClientMessage) -> Result<(), PtyError> {
        let (answer, answered) = mpsc::channel();
        session.wait_with(answer);
        if !self.link.send(message) {
            return Err(PtyError::Spawn("not connected to the server".into()));
        }
        match answered.recv_timeout(SSH_TERMINAL_START_TIMEOUT) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                Err(PtyError::Spawn("the server doesn't answer".into()))
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err(PtyError::Spawn("the connection ended".into()))
            }
        }
    }
}
