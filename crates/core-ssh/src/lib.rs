//! SSH: saved hosts, `~/.ssh/config`, `known_hosts`, login, connections
//! ([`ConnectionManager`]) and server terminals: plain ones ([`RemotePty`]) and ones
//! that outlive the connection ([`HelperPty`]); files on a server ([`SftpFs`]) and their git status ([`RemoteGit`]).
//!
//! No Tauri here: questions to the user go through [`Prompter`], secrets through
//! [`SecretStore`].

pub mod auth;
pub mod config;
pub mod connection;
pub mod error;
mod exec;
pub mod helper;
pub mod hosts;
pub mod known_hosts;
pub mod manager;
mod net;
mod pattern;
pub mod prompt;
pub mod remote_git;
pub mod remote_pty;
pub mod secrets;
pub mod server_files;
mod sftp;
pub mod sftp_fs;
mod sftp_list;
mod sftp_poll;

pub use config::{ConfigHost, default_auth, read_config};
pub use connection::{Connection, Connector};
pub use error::SshError;
pub use helper::{
    HELPER_VERSION, HelperBinary, HelperPolicy, HelperPty, HelperState, ReplaySink, RunningSession,
    Wanted,
};
pub use hosts::{AuthMethod, HostStore, SshHost, forget_unused_password};
pub use known_hosts::{KnownHosts, SavedKey, Verdict};
pub use manager::{ConnectionEvents, ConnectionInfo, ConnectionManager, ConnectionState, Problem};
pub use prompt::{Answer, Prompter, Question, Secret};
pub use remote_git::RemoteGit;
pub use remote_pty::RemotePty;
pub use secrets::{Keychain, SecretKey, SecretStore};
pub use server_files::ServerFiles;
pub use sftp_fs::SftpFs;
