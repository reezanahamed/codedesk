//! `aterm-helper` on a server: terminals that keep running when the connection breaks
//! (tech-spec §6).
//!
//! [`install`] puts it there. [`link`] talks to it through one channel per connection.
//! [`session`] is one terminal; it stays the same while the connection comes and goes.

/// The helper's folder in the server user's home. A macro, so `concat!` in the
/// scripts and paths below shares one spelling (review 12.11b #10).
macro_rules! helper_dir {
    () => {
        ".aterm"
    };
}

/// [`helper_dir!`] in the home folder, for the scripts.
pub(crate) const HOME_DIR_SH: &str = concat!("\"$HOME/", helper_dir!(), "\"");
/// Where its programs are, relative to the home folder.
pub(crate) const BIN_DIR: &str = concat!(helper_dir!(), "/bin");
/// [`BIN_DIR`] in the home folder, for the scripts.
pub(crate) const BIN_DIR_SH: &str = concat!("\"$HOME/", helper_dir!(), "/bin\"");

mod channel;
mod drawn;
pub(crate) mod install;
pub(crate) mod link;
mod pty;
mod session;

use core_common::SessionId;
use serde::Serialize;

pub use install::{HELPER_VERSION, HelperBinary, HelperPolicy};
pub use pty::{HelperPty, ReplaySink, Wanted};

/// Does the helper keep the terminals of a connection running?
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HelperState {
    /// Not looked yet.
    #[default]
    Unknown,
    /// Yes: new terminals use it.
    Active,
    /// The user doesn't want it (now).
    Declined,
    /// It can't be used.
    Unavailable {
        /// Why, for the user.
        message: String,
    },
}

/// A program that runs on a server and isn't shown here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningSession {
    /// Its id, also after opening it here.
    pub session_id: SessionId,
    /// Folder of its shell.
    pub folder: Option<String>,
    /// Program in front; `None` = not known.
    pub program: Option<String>,
    /// Nothing but the shell runs.
    pub is_shell: bool,
    /// Milliseconds since it was started.
    pub running_ms: u64,
    /// Milliseconds since its last output.
    pub quiet_ms: u64,
    /// Another app shows it (or did: servers notice a dead network late).
    pub elsewhere: bool,
}

impl From<core_helper_proto::SessionInfo> for RunningSession {
    fn from(info: core_helper_proto::SessionInfo) -> Self {
        Self {
            session_id: info.session,
            folder: info.cwd,
            is_shell: info.foreground.as_ref().is_some_and(|f| f.is_shell),
            program: info.foreground.map(|foreground| foreground.name),
            running_ms: info.running_ms,
            quiet_ms: info.quiet_ms,
            elsewhere: info.attached,
        }
    }
}
