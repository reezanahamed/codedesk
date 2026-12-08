//! Errors that end the helper.

use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Why the helper can't work.
#[derive(Debug, Error)]
pub enum HelperError {
    /// The user's home folder is not known.
    #[error("HOME is not set")]
    NoHome,
    /// Another user could get into the folder of the socket.
    #[error("{0} must be a folder of yours")]
    UnsafeFolder(PathBuf),
    /// Anything else.
    #[error("{what}: {error}")]
    Io {
        /// What was tried.
        what: &'static str,
        /// What went wrong.
        error: io::Error,
    },
}

/// Adds what was tried to an error.
pub trait Context<T> {
    /// `what` goes in front of the error.
    fn context(self, what: &'static str) -> Result<T, HelperError>;
}

impl<T, E: Into<io::Error>> Context<T> for Result<T, E> {
    fn context(self, what: &'static str) -> Result<T, HelperError> {
        self.map_err(|error| HelperError::Io {
            what,
            error: error.into(),
        })
    }
}
