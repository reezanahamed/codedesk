//! Errors from SSH. Messages never hold secrets.

use core_common::ErrorCode;
use core_config::ConfigError;
use thiserror::Error;

/// Something went wrong with a host, a login or a connection.
#[derive(Debug, Error)]
pub enum SshError {
    /// A field of a host isn't usable.
    #[error("{0}")]
    InvalidHost(String),
    /// No saved host has this id.
    #[error("this server is not saved any more")]
    HostNotFound,
    /// There is no open connection with this id.
    #[error("not connected to the server")]
    NotConnected,
    /// A connection to this host is already being made.
    #[error("already connecting to this server")]
    AlreadyConnecting,
    /// Saved hosts couldn't be read or written.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// `~/.ssh/config`, `known_hosts` or a key file couldn't be used.
    #[error("{path}: {message}")]
    File {
        /// The file.
        path: String,
        /// What went wrong.
        message: String,
    },
    /// No network connection to the server.
    #[error("{0}")]
    Unreachable(String),
    /// The user said no.
    #[error("cancelled")]
    Cancelled,
    /// The server's key is different from the saved one: blocked.
    #[error("the server's identity has changed")]
    IdentityChanged,
    /// The server's key is marked `@revoked` in `known_hosts`.
    #[error("the server's key is marked as revoked in known_hosts")]
    KeyRevoked,
    /// The server accepted none of our logins. The text is like OpenSSH's.
    #[error("Permission denied ({methods})")]
    LoginFailed {
        /// What the server would accept, e.g. `publickey,password`.
        methods: String,
    },
    /// The server hung up during the login (a broken network is [`Self::Unreachable`]).
    #[error("The server ended the login, often after too many wrong tries.")]
    LoginEnded,
    /// There is no SSH agent, or it has no keys.
    #[error("{0}")]
    Agent(String),
    /// The server is connected, but not the helper that keeps its terminals running.
    #[error("The terminals on the server can't be reached: {0}")]
    Helper(String),
    /// The connection ended or the server broke the protocol.
    #[error("{0}")]
    Protocol(String),
}

impl SshError {
    pub(crate) fn file(path: &std::path::Path, message: impl ToString) -> Self {
        Self::File {
            path: path.display().to_string(),
            message: message.to_string(),
        }
    }
}

impl From<russh::Error> for SshError {
    fn from(error: russh::Error) -> Self {
        Self::Protocol(error.to_string())
    }
}

impl ErrorCode for SshError {
    fn code(&self) -> &'static str {
        match self {
            Self::InvalidHost(_) => "ssh_invalid_host",
            Self::HostNotFound => "ssh_host_not_found",
            Self::NotConnected => "ssh_not_connected",
            Self::AlreadyConnecting => "ssh_already_connecting",
            Self::Config(error) => error.code(),
            Self::File { .. } => "ssh_file",
            Self::Unreachable(_) => "ssh_unreachable",
            Self::Cancelled => "ssh_cancelled",
            Self::IdentityChanged => "ssh_identity_changed",
            Self::KeyRevoked => "ssh_key_revoked",
            Self::LoginFailed { .. } => "ssh_login_failed",
            Self::LoginEnded => "ssh_login_ended",
            Self::Agent(_) => "ssh_agent",
            Self::Helper(_) => "ssh_helper",
            Self::Protocol(_) => "ssh_protocol",
        }
    }
}
