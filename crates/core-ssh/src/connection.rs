//! Opens SSH connections: network, server identity, login.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_common::limits::{
    SSH_CHANNEL_BUFFER_PACKETS, SSH_CONNECT_TIMEOUT, SSH_HANDSHAKE_TIMEOUT, SSH_KEEPALIVE_INTERVAL,
    SSH_KEEPALIVE_MAX, SSH_LOGIN_END_WAIT, SSH_LOGIN_STEP_TIMEOUT, SSH_WINDOW_BYTES,
};
use russh::client::{self, DisconnectReason, Handle, Msg};
use russh::keys::{Algorithm, PublicKey, PublicKeyOrCertificate};
use russh::{Channel, Disconnect, Preferred};
use tokio::sync::watch;
use tokio::time::timeout;

use crate::auth::Login;
use crate::error::SshError;
use crate::hosts::SshHost;
use crate::known_hosts::{KnownHosts, SavedKey, Verdict};
use crate::net;
use crate::prompt::{Answer, Prompter, Question};
use crate::secrets::SecretStore;

/// Connections opened for one `connect`: one per answered identity question.
const IDENTITY_ROUNDS: usize = 3;

/// The refused key of a server and why it was refused.
type Refused = Arc<Mutex<Option<(PublicKey, Result<Verdict, SshError>)>>>;

/// Receives what the server does outside of requests.
pub(crate) struct ClientHandler {
    known_hosts: KnownHosts,
    host: String,
    port: u16,
    refused: Refused,
    /// The server said goodbye (an SSH disconnect message), the network didn't break.
    hung_up: Arc<AtomicBool>,
    /// Dropped with the handler when the connection ends.
    _open: watch::Sender<()>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // We never ask for certificates.
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else {
            return Ok(false);
        };
        let verdict = self.known_hosts.check(&self.host, self.port, key);
        if matches!(verdict, Ok(Verdict::Known)) {
            return Ok(true);
        }
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) = Some((key.clone(), verdict));
        Ok(false)
    }

    async fn disconnected(
        &mut self,
        reason: DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        match reason {
            DisconnectReason::ReceivedDisconnect(_) => {
                self.hung_up.store(true, Ordering::SeqCst);
                Ok(())
            }
            DisconnectReason::Error(error) => Err(error),
        }
    }
}

/// The end of a connection's handler, so the end of the connection.
async fn wait_closed(mut closed: watch::Receiver<()>) {
    // Nothing is ever sent: an error means the handler is gone.
    while closed.changed().await.is_ok() {}
}

/// A connection opened, not logged in yet.
struct Opened {
    handle: Handle<ClientHandler>,
    closed: watch::Receiver<()>,
    hung_up: Arc<AtomicBool>,
}

/// An open, logged-in connection.
pub struct Connection {
    handle: Handle<ClientHandler>,
    closed: watch::Receiver<()>,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("closed", &self.handle.is_closed())
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// A new channel for a terminal or a command.
    pub async fn open_channel(&self) -> Result<Channel<Msg>, SshError> {
        Ok(self.handle.channel_open_session().await?)
    }

    /// Waits until the connection has ended, for whatever reason.
    pub async fn closed(&self) {
        wait_closed(self.closed.clone()).await;
    }

    /// How long a question takes to the server and back (an SSH keepalive with an
    /// answer, which every server gives; no channel, nothing runs there).
    ///
    /// # Errors
    /// [`SshError::Unreachable`] without an answer within `limit`,
    /// [`SshError::NotConnected`] when the connection has ended.
    pub async fn round_trip(&self, limit: Duration) -> Result<Duration, SshError> {
        let started = Instant::now();
        let answer = timeout(limit, self.handle.send_ping())
            .await
            .map_err(|_| SshError::Unreachable("the server doesn't answer".into()))?;
        // A connection that ends meanwhile also ends the wait, or the ping fails
        // because it has ended already (review 12.11b #5).
        if self.handle.is_closed() {
            return Err(SshError::NotConnected);
        }
        answer?;
        if self.handle.is_closed() {
            return Err(SshError::NotConnected);
        }
        Ok(started.elapsed())
    }

    /// Says goodbye to the server.
    pub async fn disconnect(&self) {
        let said = self
            .handle
            .disconnect(Disconnect::ByApplication, "", "")
            .await;
        if let Err(error) = said {
            tracing::debug!(%error, "the connection was already closed");
        }
    }
}

/// A login that ended: a refusal when the server hung up (too many tries: don't try
/// again by itself), the network when it just broke (auto-reconnect goes on).
async fn why_ended(host: &SshHost, opened: Opened) -> SshError {
    // The handler hears the last news before it ends.
    let _ = timeout(SSH_LOGIN_END_WAIT, wait_closed(opened.closed.clone())).await;
    if opened.hung_up.load(Ordering::SeqCst) {
        SshError::LoginEnded
    } else {
        SshError::Unreachable(format!(
            "{}: the connection broke during the login",
            host.host
        ))
    }
}

/// Opens connections.
pub struct Connector {
    home: PathBuf,
    known_hosts: KnownHosts,
    agent_socket: Option<PathBuf>,
    secrets: Arc<dyn SecretStore>,
    login_step_timeout: Duration,
}

impl fmt::Debug for Connector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connector")
            .field("known_hosts", &self.known_hosts)
            .finish_non_exhaustive()
    }
}

impl Connector {
    /// `home` is for `~/` in key paths, `agent_socket` is `$SSH_AUTH_SOCK`.
    #[must_use]
    pub fn new(
        home: &Path,
        known_hosts: KnownHosts,
        agent_socket: Option<PathBuf>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            home: home.to_path_buf(),
            known_hosts,
            agent_socket,
            secrets,
            login_step_timeout: SSH_LOGIN_STEP_TIMEOUT,
        }
    }

    /// Another limit than [`SSH_LOGIN_STEP_TIMEOUT`] (for tests).
    #[must_use]
    pub fn with_login_step_timeout(mut self, limit: Duration) -> Self {
        self.login_step_timeout = limit;
        self
    }

    /// Connects and logs in. Questions go to `prompter`.
    pub async fn connect(
        &self,
        host: &SshHost,
        prompter: &dyn Prompter,
    ) -> Result<Connection, SshError> {
        for _ in 0..IDENTITY_ROUNDS {
            let refused = Refused::default();
            match self.open(host, &refused).await {
                Ok(mut opened) => {
                    let login = Login {
                        handle: &mut opened.handle,
                        host,
                        home: &self.home,
                        agent_socket: self.agent_socket.as_deref(),
                        secrets: &self.secrets,
                        prompter,
                        step_timeout: self.login_step_timeout,
                    };
                    return match login.run().await {
                        Ok(()) => Ok(Connection {
                            handle: opened.handle,
                            closed: opened.closed,
                        }),
                        Err(SshError::LoginEnded) => Err(why_ended(host, opened).await),
                        Err(error) => Err(error),
                    };
                }
                Err(error) => {
                    let refused = refused
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    let Some((key, verdict)) = refused else {
                        return Err(error);
                    };
                    // The connection is closed while the user thinks: servers hang up
                    // after about two minutes. The next round accepts only the saved key.
                    self.ask_identity(host, &key, verdict?, prompter).await?;
                }
            }
        }
        Err(SshError::IdentityChanged)
    }

    /// Network and encryption, with the server's identity checked.
    async fn open(&self, host: &SshHost, refused: &Refused) -> Result<Opened, SshError> {
        let config = client::Config {
            preferred: Preferred {
                key: self.key_order(host)?,
                ..Preferred::default()
            },
            keepalive_interval: Some(SSH_KEEPALIVE_INTERVAL),
            keepalive_max: SSH_KEEPALIVE_MAX,
            window_size: SSH_WINDOW_BYTES,
            channel_buffer_size: SSH_CHANNEL_BUFFER_PACKETS,
            // Every key press is a small packet.
            nodelay: true,
            ..client::Config::default()
        };
        let unreachable = |why: &str| SshError::Unreachable(format!("{}: {why}", host.host));
        let stream = net::connect(&host.host, host.port);
        let stream = timeout(SSH_CONNECT_TIMEOUT, stream)
            .await
            .map_err(|_| unreachable("no answer"))?
            .map_err(|error| unreachable(&error.to_string()))?;
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "couldn't set nodelay");
        }
        let (open, closed) = watch::channel(());
        let hung_up = Arc::default();
        let handler = ClientHandler {
            known_hosts: self.known_hosts.clone(),
            host: host.host.clone(),
            port: host.port,
            refused: Arc::clone(refused),
            hung_up: Arc::clone(&hung_up),
            _open: open,
        };
        let handshake = client::connect_stream(Arc::new(config), stream, handler);
        let handle = timeout(SSH_HANDSHAKE_TIMEOUT, handshake)
            .await
            .map_err(|_| unreachable("the server doesn't answer like an SSH server"))??;
        Ok(Opened {
            handle,
            closed,
            hung_up,
        })
    }

    /// Key types to ask the server for: the ones we know first, never SHA-1.
    fn key_order(&self, host: &SshHost) -> Result<Cow<'static, [Algorithm]>, SshError> {
        let known = self.known_hosts.algorithms(&host.host, host.port)?;
        let is_rsa = |algorithm: &Algorithm| matches!(algorithm, Algorithm::Rsa { .. });
        let is_known = |algorithm: &Algorithm| {
            known
                .iter()
                .any(|known| known == algorithm || (is_rsa(known) && is_rsa(algorithm)))
        };
        let mut order: Vec<Algorithm> = Preferred::DEFAULT
            .key
            .iter()
            .filter(|algorithm| **algorithm != Algorithm::Rsa { hash: None })
            .cloned()
            .collect();
        // Stable: the order stays the same otherwise.
        order.sort_by_key(|algorithm| !is_known(algorithm));
        Ok(Cow::Owned(order))
    }

    async fn ask_identity(
        &self,
        host: &SshHost,
        key: &PublicKey,
        verdict: Verdict,
        prompter: &dyn Prompter,
    ) -> Result<(), SshError> {
        let now = SavedKey::from(key);
        match verdict {
            Verdict::Known => Ok(()),
            Verdict::Revoked => Err(SshError::KeyRevoked),
            Verdict::Unknown => match prompter.ask(Question::TrustHost { key: now }).await {
                Answer::Yes => self.known_hosts.add(&host.host, host.port, key),
                _ => Err(SshError::Cancelled),
            },
            Verdict::Changed(saved) => {
                tracing::warn!("a server's identity has changed; connection blocked");
                match prompter.ask(Question::IdentityChanged { saved, now }).await {
                    Answer::Yes => self.known_hosts.replace(&host.host, host.port, key),
                    _ => Err(SshError::IdentityChanged),
                }
            }
        }
    }
}
