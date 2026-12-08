//! Connections by id: shared by all tabs of a host, reconnected when they break.
//!
//! A connection keeps its id when it is made again, so tabs stay valid. At any time
//! one task owns it: [`ConnectionManager::connect`], then `watch` until it ends.

mod files;
mod helper;

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use core_common::limits::{SSH_RECONNECT_DELAYS, SSH_ROUND_TRIP_TIMEOUT, SSH_SHUTDOWN_TIMEOUT};
use core_common::{ConnectionId, ErrorCode, HostId};
use serde::Serialize;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

use crate::connection::{Connection, Connector};
use crate::error::SshError;
use crate::helper::link::Link;
use crate::helper::{HelperBinary, HelperPolicy, HelperState};
use crate::hosts::SshHost;
use crate::prompt::{Answer, AnswerFuture, Prompter, Question, Secret};
use crate::remote_pty::RemotePty;
use crate::sftp_fs::SftpFs;

/// Why a connection ended or couldn't be made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Stable code ([`ErrorCode`]).
    pub code: &'static str,
    /// Plain English.
    pub message: String,
}

impl From<&SshError> for Problem {
    fn from(error: &SshError) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}

/// What a connection does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConnectionState {
    /// The user asked for it.
    Connecting,
    /// Ready.
    Connected,
    /// It broke; the app tries again by itself.
    Reconnecting {
        /// This try, from 1.
        attempt: usize,
        /// Tries before the app gives up.
        attempts: usize,
        /// The try starts after this long; 0 = it runs now.
        wait_ms: u64,
    },
    /// Over until the user connects again.
    Disconnected {
        /// `None`: the user wanted it.
        error: Option<Problem>,
    },
}

/// Payload of `ssh://state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    /// The connection.
    pub connection_id: ConnectionId,
    /// Its saved host.
    pub host_id: HostId,
    /// The host's name.
    pub name: String,
    /// What it does now.
    pub state: ConnectionState,
    /// Do terminals keep running when it breaks?
    pub helper: HelperState,
}

/// How the manager talks to the app.
pub trait ConnectionEvents: Send + Sync {
    /// A state changed. Must return quickly and not call the manager.
    fn state(&self, info: ConnectionInfo);
    /// Who answers the questions while connecting to `host`.
    fn prompter(&self, host: &SshHost) -> Arc<dyn Prompter>;
    /// May the helper be installed?
    fn helper_policy(&self) -> HelperPolicy {
        HelperPolicy::default()
    }
    /// The helpers that come with the app.
    fn helper_binaries(&self) -> &'static [HelperBinary] {
        &[]
    }
}

/// Wishes of the user for the task that owns the connection.
#[derive(Default)]
struct Wishes {
    disconnect: Notify,
    retry: Notify,
    /// The host was removed: the entry goes once it is disconnected.
    forget: AtomicBool,
}

struct Entry {
    host: SshHost,
    state: ConnectionState,
    connection: Option<Arc<Connection>>,
    wishes: Arc<Wishes>,
    /// Stays when the connection is made again: it has the terminals.
    link: Arc<Link>,
    /// The SFTP channel of `connection`, opened when first needed.
    sftp: Option<Arc<SftpFs>>,
}

struct Inner {
    connector: Connector,
    events: Arc<dyn ConnectionEvents>,
    delays: Vec<Duration>,
    entries: Mutex<HashMap<ConnectionId, Entry>>,
}

/// All connections. Clones share them.
#[derive(Clone)]
pub struct ConnectionManager(Arc<Inner>);

impl fmt::Debug for ConnectionManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionManager")
            .field("connections", &self.lock().len())
            .finish_non_exhaustive()
    }
}

impl ConnectionManager {
    /// No connections yet.
    #[must_use]
    pub fn new(connector: Connector, events: Arc<dyn ConnectionEvents>) -> Self {
        Self::with_delays(connector, events, SSH_RECONNECT_DELAYS.to_vec())
    }

    /// Other waiting times than [`SSH_RECONNECT_DELAYS`] (for tests).
    #[must_use]
    pub fn with_delays(
        connector: Connector,
        events: Arc<dyn ConnectionEvents>,
        delays: Vec<Duration>,
    ) -> Self {
        Self(Arc::new(Inner {
            connector,
            events,
            delays,
            entries: Mutex::default(),
        }))
    }

    /// Connects to `host`, or gives the connection it already has. With another address,
    /// port or user it gets a connection of its own: tabs never move to another server.
    pub async fn connect(&self, host: SshHost) -> Result<ConnectionId, SshError> {
        let wishes = Arc::new(Wishes::default());
        let (id, link) = {
            let mut entries = self.lock();
            let known = entries
                .iter()
                .find(|(_, entry)| entry.host.id == host.id && entry.host.same_target(&host));
            let (id, link) = match known {
                None => (ConnectionId::new(), Arc::default()),
                Some((id, entry)) => match entry.state {
                    ConnectionState::Connected => {
                        // The name or the login may have been edited (review 12.11b #3).
                        let id = *id;
                        if let Some(entry) = entries.get_mut(&id)
                            && entry.host != host
                        {
                            entry.host = host;
                            self.0.events.state(info(id, entry));
                        }
                        return Ok(id);
                    }
                    ConnectionState::Disconnected { .. } => (*id, Arc::clone(&entry.link)),
                    _ => return Err(SshError::AlreadyConnecting),
                },
            };
            let entry = Entry {
                host: host.clone(),
                state: ConnectionState::Connecting,
                connection: None,
                wishes: Arc::clone(&wishes),
                link: Arc::clone(&link),
                sftp: None,
            };
            self.0.events.state(info(id, &entry));
            entries.insert(id, entry);
            (id, link)
        };
        let prompter = Arc::new(Memory::new(self.0.events.prompter(&host)));
        let result = tokio::select! {
            result = self.open(&host, prompter.as_ref(), &link) => result,
            () = wishes.disconnect.notified() => Err(SshError::Cancelled),
        };
        match result {
            Ok(connection) => {
                let connection = Arc::new(connection);
                self.connected(id, &connection);
                let manager = self.clone();
                tokio::spawn(async move {
                    manager.watch(id, connection, prompter, wishes, link).await;
                });
                Ok(id)
            }
            Err(error) => {
                self.failed(id, &error);
                Err(error)
            }
        }
    }

    /// Logs in and gets the helper ready.
    async fn open(
        &self,
        host: &SshHost,
        prompter: &dyn Prompter,
        link: &Arc<Link>,
    ) -> Result<Connection, SshError> {
        let connection = self.0.connector.connect(host, prompter).await?;
        if let Err(error) = self.set_up_helper(link, &connection, prompter).await {
            connection.disconnect().await;
            return Err(error);
        }
        Ok(connection)
    }

    /// Ends a connection, or the try to make one.
    pub fn disconnect(&self, id: ConnectionId) {
        if let Some(entry) = self.lock().get(&id)
            && !matches!(entry.state, ConnectionState::Disconnected { .. })
        {
            entry.wishes.disconnect.notify_one();
        }
    }

    /// Ends the connections of a host that was removed (several if it was edited).
    pub fn disconnect_host(&self, host: HostId) {
        let ids: Vec<_> = self
            .lock()
            .iter()
            .filter(|(_, entry)| entry.host.id == host)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.forget(id);
        }
    }

    /// Ends the connection and forgets it (review 12.11b #7).
    fn forget(&self, id: ConnectionId) {
        let mut entries = self.lock();
        let Some(entry) = entries.get(&id) else {
            return;
        };
        if matches!(entry.state, ConnectionState::Disconnected { .. }) {
            entries.remove(&id);
        } else {
            entry.wishes.forget.store(true, Ordering::Relaxed);
            entry.wishes.disconnect.notify_one();
        }
    }

    /// "Reconnect now": don't wait for the next automatic try.
    pub fn retry_now(&self, id: ConnectionId) {
        if let Some(entry) = self.lock().get(&id)
            && matches!(entry.state, ConnectionState::Reconnecting { wait_ms, .. } if wait_ms > 0)
        {
            entry.wishes.retry.notify_one();
        }
    }

    /// How long a question takes to the server of `id` and back (status bar).
    ///
    /// # Errors
    /// [`SshError::NotConnected`] while there is no connection; no answer in time.
    pub async fn round_trip(&self, id: ConnectionId) -> Result<Duration, SshError> {
        let connection = self
            .lock()
            .get(&id)
            .and_then(|entry| entry.connection.clone());
        let connection = connection.ok_or(SshError::NotConnected)?;
        connection.round_trip(SSH_ROUND_TRIP_TIMEOUT).await
    }

    /// Starts terminals through this connection. `runtime`: where it was made.
    pub fn pty(&self, id: ConnectionId, runtime: Handle) -> Result<RemotePty, SshError> {
        let entries = self.lock();
        let connection = entries.get(&id).and_then(|entry| entry.connection.clone());
        let connection = connection.ok_or(SshError::NotConnected)?;
        Ok(RemotePty::new(connection, runtime))
    }

    /// Says goodbye to all servers (the app quits).
    pub async fn shutdown(&self) {
        let open: Vec<_> = self
            .lock()
            .values_mut()
            .filter_map(|entry| {
                entry.wishes.disconnect.notify_one();
                entry.connection.take()
            })
            .collect();
        let goodbye = async {
            for connection in open {
                connection.disconnect().await;
            }
        };
        let _ = timeout(SSH_SHUTDOWN_TIMEOUT, goodbye).await;
    }

    /// Until the connection is over for good.
    async fn watch(
        &self,
        id: ConnectionId,
        mut connection: Arc<Connection>,
        prompter: Arc<Memory>,
        wishes: Arc<Wishes>,
        link: Arc<Link>,
    ) {
        prompter.repeat();
        loop {
            tokio::select! {
                () = connection.closed() => {}
                () = link.broken() => {
                    // Often the first sign that the connection breaks. Else: again, and
                    // if that doesn't work, with a new connection.
                    if link.is_open() || link.open(&connection, false).await.is_ok() {
                        continue;
                    }
                    connection.disconnect().await;
                }
                () = wishes.disconnect.notified() => {
                    self.set(id, ConnectionState::Disconnected { error: None }, None);
                    connection.disconnect().await;
                    return;
                }
            }
            tracing::info!("the connection to a server broke");
            let again = tokio::select! {
                again = self.reconnect(id, prompter.as_ref(), &wishes, &link) => again,
                () = wishes.disconnect.notified() => Err(SshError::Cancelled),
            };
            match again {
                Ok(new) => connection = new,
                Err(error) => return self.failed(id, &error),
            }
        }
    }

    async fn reconnect(
        &self,
        id: ConnectionId,
        prompter: &dyn Prompter,
        wishes: &Wishes,
        link: &Arc<Link>,
    ) -> Result<Arc<Connection>, SshError> {
        let attempts = self.0.delays.len();
        let mut last = SshError::NotConnected;
        for (index, delay) in self.0.delays.iter().enumerate() {
            let trying = |wait: Duration| ConnectionState::Reconnecting {
                attempt: index + 1,
                attempts,
                wait_ms: u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
            };
            // A "Reconnect now" that came after the last wait ended counts for that
            // wait, not this one (review 12.11b #4).
            tokio::select! {
                biased;
                () = wishes.retry.notified() => {}
                () = std::future::ready(()) => {}
            }
            self.set(id, trying(*delay), None);
            tokio::select! {
                () = sleep(*delay) => {}
                () = wishes.retry.notified() => {}
            }
            self.set(id, trying(Duration::ZERO), None);
            // The saved host as it is now: it may have been edited meanwhile.
            let Some(host) = self.lock().get(&id).map(|entry| entry.host.clone()) else {
                return Err(SshError::Cancelled);
            };
            match self.open(&host, prompter, link).await {
                Ok(connection) => {
                    let connection = Arc::new(connection);
                    self.connected(id, &connection);
                    return Ok(connection);
                }
                // The network. Everything else needs the user: trying a refused login
                // again and again can get the user's address blocked.
                Err(
                    error
                    @ (SshError::Unreachable(_) | SshError::Protocol(_) | SshError::Helper(_)),
                ) => last = error,
                Err(error) => return Err(error),
            }
        }
        Err(last)
    }

    fn connected(&self, id: ConnectionId, connection: &Arc<Connection>) {
        let connection = Some(Arc::clone(connection));
        self.set(id, ConnectionState::Connected, connection);
    }

    fn failed(&self, id: ConnectionId, error: &SshError) {
        let error = (!matches!(error, SshError::Cancelled)).then(|| Problem::from(error));
        self.set(id, ConnectionState::Disconnected { error }, None);
    }

    /// The event is sent under the lock, so events keep their order.
    fn set(&self, id: ConnectionId, state: ConnectionState, connection: Option<Arc<Connection>>) {
        let mut entries = self.lock();
        if let Some(entry) = entries.get_mut(&id) {
            entry.state = state;
            let same = match (&entry.connection, &connection) {
                (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                _ => false,
            };
            if !same {
                // Its channel belonged to the old connection.
                entry.sftp = None;
            }
            entry.connection = connection;
            self.0.events.state(info(id, entry));
            let gone = matches!(entry.state, ConnectionState::Disconnected { .. })
                && entry.wishes.forget.load(Ordering::Relaxed);
            if gone {
                entries.remove(&id);
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<ConnectionId, Entry>> {
        // Every change is a few plain assignments.
        self.0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn info(connection_id: ConnectionId, entry: &Entry) -> ConnectionInfo {
    ConnectionInfo {
        connection_id,
        host_id: entry.host.id,
        name: entry.host.name.clone(),
        state: entry.state.clone(),
        helper: entry.link.helper(),
    }
}

/// Remembers typed passwords and passphrases in memory while the connection lives, so
/// that an automatic reconnect doesn't ask. One-time codes are always asked.
struct Memory {
    user: Arc<dyn Prompter>,
    state: Mutex<MemoryState>,
}

#[derive(Default)]
struct MemoryState {
    /// The first login is done: give the remembered answers.
    repeating: bool,
    /// By question, as asked the first time.
    answers: Vec<(Question, Secret)>,
}

impl Memory {
    fn new(user: Arc<dyn Prompter>) -> Self {
        Self {
            user,
            state: Mutex::default(),
        }
    }

    fn repeat(&self) {
        self.lock().repeating = true;
    }

    fn lock(&self) -> MutexGuard<'_, MemoryState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remember(&self, question: Question, answer: &Answer) {
        if let Answer::Secret { secret, .. } = answer {
            let mut state = self.lock();
            state.answers.retain(|(known, _)| *known != question);
            state.answers.push((question, secret.clone()));
        }
    }
}

impl Prompter for Memory {
    fn ask(&self, question: Question) -> AnswerFuture<'_> {
        let (first, again) = match &question {
            Question::Password { again } => (Question::Password { again: false }, *again),
            Question::Passphrase { path, again } => (
                Question::Passphrase {
                    path: path.clone(),
                    again: false,
                },
                *again,
            ),
            _ => return self.user.ask(question),
        };
        let known = {
            let state = self.lock();
            let known = state.answers.iter().find(|(known, _)| *known == first);
            known
                .filter(|_| state.repeating && !again)
                .map(|(_, secret)| secret.clone())
        };
        if let Some(secret) = known {
            let remember = false;
            return Box::pin(async move { Answer::Secret { secret, remember } });
        }
        Box::pin(async move {
            let answer = self.user.ask(question).await;
            self.remember(first, &answer);
            answer
        })
    }
}
