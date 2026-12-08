//! `SessionManager`: all running terminal sessions, by id.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_common::SessionId;
use core_common::limits::SESSION_ID_ENV;

use crate::backend::{ExitSink, OutputSink, PtyBackend, PtySession, SessionCallbacks};
use crate::error::PtyError;
use crate::foreground::ForegroundProcess;
use crate::types::{ExitInfo, PtySize, SpawnOptions};

/// Called once when a managed session has ended, with its id.
pub type SessionExitSink = Box<dyn FnOnce(SessionId, ExitInfo) + Send>;

/// `None` while the session is still starting.
type SessionMap = HashMap<SessionId, Option<Arc<dyn PtySession>>>;

#[derive(Default)]
struct Sessions {
    map: SessionMap,
    /// Set by `shutdown`: nothing new may start.
    shut_down: bool,
}

impl Sessions {
    fn running(&self) -> impl Iterator<Item = (SessionId, &Arc<dyn PtySession>)> {
        self.map
            .iter()
            .filter_map(|(id, session)| Some((*id, session.as_ref()?)))
    }
}

#[derive(Default)]
struct Registry {
    sessions: Mutex<Sessions>,
    /// Notified whenever a session is removed (used by `shutdown`).
    removed: Condvar,
}

impl Registry {
    fn lock(&self) -> MutexGuard<'_, Sessions> {
        // Inserting/removing one entry can't leave the map half-changed.
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remove(&self, id: SessionId) {
        self.lock().map.remove(&id);
        self.removed.notify_all();
    }
}

/// Starts sessions and finds them again by [`SessionId`]. A session removes
/// itself when its program ends. Cloning is cheap and gives a handle to the
/// same sessions (used by the [`crate::ForegroundMonitor`] thread).
#[derive(Clone)]
pub struct SessionManager {
    backend: Arc<dyn PtyBackend>,
    registry: Arc<Registry>,
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionManager")
            .field("sessions", &self.len())
            .finish_non_exhaustive()
    }
}

impl SessionManager {
    /// A manager that starts sessions with `backend`.
    pub fn new(backend: Arc<dyn PtyBackend>) -> Self {
        Self {
            backend,
            registry: Arc::new(Registry::default()),
        }
    }

    /// Start a session. `on_exit` runs after its last output; by then the
    /// session is already removed. The program finds its session id in
    /// [`SESSION_ID_ENV`].
    pub fn spawn(
        &self,
        options: SpawnOptions,
        on_output: OutputSink,
        on_exit: SessionExitSink,
    ) -> Result<SessionId, PtyError> {
        self.spawn_with(self.backend.as_ref(), options, on_output, on_exit)
    }

    /// Like [`SessionManager::spawn`], with another backend: a server.
    pub fn spawn_with(
        &self,
        backend: &dyn PtyBackend,
        options: SpawnOptions,
        on_output: OutputSink,
        on_exit: SessionExitSink,
    ) -> Result<SessionId, PtyError> {
        let id = SessionId::new();
        self.spawn_as(id, backend, options, on_output, on_exit)?;
        Ok(id)
    }

    /// Like [`SessionManager::spawn_with`], with an id chosen before: a terminal of
    /// aterm-helper has the same id on the server. Fails if the id is in use here.
    pub fn spawn_as(
        &self,
        id: SessionId,
        backend: &dyn PtyBackend,
        mut options: SpawnOptions,
        on_output: OutputSink,
        on_exit: SessionExitSink,
    ) -> Result<(), PtyError> {
        options
            .env
            .push((SESSION_ID_ENV.to_owned(), id.to_string()));
        let registry = Arc::downgrade(&self.registry);
        let on_exit: ExitSink = Box::new(move |info| {
            if let Some(registry) = registry.upgrade() {
                registry.remove(id);
            }
            on_exit(id, info);
        });
        {
            let mut sessions = self.registry.lock();
            if sessions.shut_down {
                return Err(PtyError::Spawn("the app is closing".into()));
            }
            if sessions.map.contains_key(&id) {
                return Err(PtyError::Spawn("this terminal is open already".into()));
            }
            sessions.map.insert(id, None);
        }
        // Not under the lock: a slow start (SSH) must not block other terminals.
        let started = backend.spawn(options, SessionCallbacks { on_output, on_exit });
        let session: Arc<dyn PtySession> = match started {
            Ok(session) => Arc::from(session),
            Err(error) => {
                self.registry.remove(id);
                return Err(error);
            }
        };
        let shut_down = {
            let mut sessions = self.registry.lock();
            // No entry: the program has already ended and was removed.
            if let Some(entry) = sessions.map.get_mut(&id) {
                *entry = Some(Arc::clone(&session));
            }
            sessions.shut_down
        };
        // `shutdown` could not see this session yet.
        if shut_down && let Err(error) = session.quit() {
            tracing::warn!(%error, "couldn't stop a terminal session");
        }
        Ok(())
    }

    /// Send keyboard input.
    pub fn write(&self, id: SessionId, data: Vec<u8>) -> Result<(), PtyError> {
        self.get(id)?.write(data)
    }

    /// Change the terminal size.
    pub fn resize(&self, id: SessionId, size: PtySize) -> Result<(), PtyError> {
        self.get(id)?.resize(size)
    }

    /// The UI has drawn `bytes` of this session's output.
    pub fn ack(&self, id: SessionId, bytes: usize) -> Result<(), PtyError> {
        self.get(id)?.ack(bytes);
        Ok(())
    }

    /// End a session's program. It is removed once it has exited.
    pub fn kill(&self, id: SessionId) -> Result<(), PtyError> {
        self.get(id)?.kill()
    }

    /// Stop showing a session; its program runs on if it can ([`PtySession::detach`]).
    pub fn detach(&self, id: SessionId) -> Result<(), PtyError> {
        self.get(id)?.detach()
    }

    /// Process id of a session's program.
    pub fn pid(&self, id: SessionId) -> Result<Option<u32>, PtyError> {
        Ok(self.get(id)?.pid())
    }

    /// The program in a session's foreground (`None` if it can't be found).
    pub fn foreground(&self, id: SessionId) -> Result<Option<ForegroundProcess>, PtyError> {
        Ok(self.get(id)?.foreground())
    }

    /// The foreground program of every running session.
    #[must_use]
    pub fn foreground_all(&self) -> Vec<(SessionId, Option<ForegroundProcess>)> {
        // Copy the list first: reading /proc must not hold the lock.
        let sessions: Vec<_> = self
            .registry
            .lock()
            .running()
            .map(|(id, session)| (id, Arc::clone(session)))
            .collect();
        sessions
            .into_iter()
            .map(|(id, session)| (id, session.foreground()))
            .collect()
    }

    /// Number of running sessions (also the ones that are still starting).
    #[must_use]
    pub fn len(&self) -> usize {
        self.registry.lock().map.len()
    }

    /// `true` when no session is running.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// End every session ([`PtySession::quit`]) and wait (at most `timeout`) until all have exited.
    /// Returns `true` if all exited in time. Used when the app quits:
    /// nothing can be started afterwards.
    pub fn shutdown(&self, timeout: Duration) -> bool {
        let sessions: Vec<_> = {
            let mut sessions = self.registry.lock();
            sessions.shut_down = true;
            sessions.running().map(|(_, s)| Arc::clone(s)).collect()
        };
        for session in sessions {
            if let Err(error) = session.quit() {
                tracing::warn!(%error, "couldn't stop a terminal session");
            }
        }
        let deadline = Instant::now() + timeout;
        let mut sessions = self.registry.lock();
        while !sessions.map.is_empty() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!(
                    left = sessions.map.len(),
                    "terminal sessions still running at quit"
                );
                return false;
            }
            sessions = self
                .registry
                .removed
                .wait_timeout(sessions, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    fn get(&self, id: SessionId) -> Result<Arc<dyn PtySession>, PtyError> {
        self.registry
            .lock()
            .map
            .get(&id)
            .cloned()
            .flatten()
            .ok_or(PtyError::NotFound(id))
    }
}
