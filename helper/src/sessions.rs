//! `Sessions`: all sessions of the daemon, by id.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use core_common::SessionId;
use core_common::limits::{HELPER_ENDED_KEEP, HELPER_SESSIONS_MAX};
use core_helper_proto::{ProblemKind, ServerMessage, SessionInfo};
use core_pty::PtyError;

use crate::connection::Connection;
use crate::session::Session;

/// Why a request failed, for the app.
#[derive(Debug)]
pub struct Problem {
    /// For the program.
    pub kind: ProblemKind,
    /// For people.
    pub message: String,
}

impl Problem {
    /// A problem with a message.
    pub fn new(kind: ProblemKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The same for the app.
    pub fn into_message(self, session: Option<SessionId>) -> ServerMessage {
        ServerMessage::Problem {
            session,
            kind: self.kind,
            message: self.message,
        }
    }
}

impl From<PtyError> for Problem {
    fn from(error: PtyError) -> Self {
        let kind = match error {
            PtyError::Spawn(_) => ProblemKind::SpawnFailed,
            PtyError::NotFound(_) | PtyError::Closed => ProblemKind::NotFound,
            PtyError::InvalidSize { .. } | PtyError::Io(_) => ProblemKind::Invalid,
        };
        Self::new(kind, error.to_string())
    }
}

/// `None` while the program is being started.
type SessionMap = HashMap<SessionId, Option<Arc<Session>>>;

/// See the module docs. The map is only locked for quick work.
#[derive(Default)]
pub struct Sessions(Mutex<SessionMap>);

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, SessionMap> {
        // Inserting or removing one entry can't leave the map half-changed.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn all(&self) -> Vec<Arc<Session>> {
        self.lock().values().flatten().cloned().collect()
    }

    /// Keeps a place for a program that is being started; [`Sessions::fill`] must follow.
    pub fn reserve(&self, id: SessionId) -> Result<(), Problem> {
        let mut sessions = self.lock();
        if sessions.contains_key(&id) {
            let message = "this session exists already";
            return Err(Problem::new(ProblemKind::AlreadyExists, message));
        }
        if sessions.len() >= HELPER_SESSIONS_MAX {
            let message = format!("more than {HELPER_SESSIONS_MAX} sessions");
            return Err(Problem::new(ProblemKind::TooMany, message));
        }
        sessions.insert(id, None);
        Ok(())
    }

    /// The program was started, or not: then its place is free again.
    pub fn fill(
        &self,
        id: SessionId,
        started: Result<Arc<Session>, PtyError>,
    ) -> Result<(), Problem> {
        let mut sessions = self.lock();
        match started {
            Ok(session) => {
                sessions.insert(id, Some(session));
                Ok(())
            }
            Err(error) => {
                sessions.remove(&id);
                Err(error.into())
            }
        }
    }

    /// Finds one, also if its program has ended.
    pub fn get(&self, id: SessionId) -> Result<Arc<Session>, Problem> {
        match self.lock().get(&id) {
            Some(Some(session)) => Ok(Arc::clone(session)),
            Some(None) => {
                let message = "the program is still being started";
                Err(Problem::new(ProblemKind::Starting, message))
            }
            None => Err(PtyError::NotFound(id).into()),
        }
    }

    /// Finds one only if the app of `connection` shows it.
    pub fn shown_by(&self, id: SessionId, connection: &Connection) -> Option<Arc<Session>> {
        self.get(id)
            .ok()
            .filter(|session| session.is_shown_by(connection))
    }

    /// The running ones, oldest first.
    pub fn list(&self) -> Vec<SessionInfo> {
        let sessions = self.all();
        let mut list: Vec<_> = sessions.iter().filter_map(|s| s.info()).collect();
        list.sort_by_key(|info| std::cmp::Reverse(info.running_ms));
        list
    }

    /// The app of `connection` is gone.
    pub fn detach_all(&self, connection: &Connection) {
        for session in self.all() {
            session.detach(connection);
        }
    }

    /// Regular look at all of them; forgets the finished ones.
    pub fn check(&self, now: Instant) {
        for session in self.all() {
            session.check(now);
        }
        self.lock().retain(|_, session| {
            let session = session.as_ref();
            !session.is_some_and(|session| session.is_finished(now, HELPER_ENDED_KEEP))
        });
    }

    /// Nothing to keep alive, and nothing being started?
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finding 3 of the review: a start on a dead network drive blocked everything.
    #[test]
    fn a_slow_start_blocks_nothing() {
        let sessions = Sessions::default();
        let id = SessionId::new();
        sessions.reserve(id).unwrap();
        // Being started now.
        assert!(!sessions.is_empty());
        assert!(sessions.list().is_empty());
        sessions.check(Instant::now());
        let kind = |result: Result<(), Problem>| result.unwrap_err().kind;
        let found = sessions.get(id).map(drop);
        assert_eq!(kind(found), ProblemKind::Starting);
        assert_eq!(kind(sessions.reserve(id)), ProblemKind::AlreadyExists);

        let failed = sessions.fill(id, Err(PtyError::Spawn("no".into())));
        assert_eq!(kind(failed), ProblemKind::SpawnFailed);
        assert!(sessions.is_empty());
    }
}
