//! Errors from running git.

use core_common::{ErrorCode, ProcessError};
use thiserror::Error;

/// `git status` could not give an answer. The UI shows no marks then; the tree
/// itself keeps working.
#[derive(Debug, Error)]
pub enum GitError {
    /// git ran longer than `GIT_STATUS_TIMEOUT` and was stopped.
    #[error("git took too long and was stopped")]
    Timeout,

    /// git ended with an error. `message` is git's first error line.
    #[error("git failed: {message}")]
    Failed {
        /// First line of git's error output.
        message: String,
    },

    /// Starting git or reading its output failed.
    #[error("couldn't run git: {0}")]
    Io(#[from] std::io::Error),
}

impl From<ProcessError> for GitError {
    fn from(error: ProcessError) -> Self {
        match error {
            ProcessError::Timeout => Self::Timeout,
            ProcessError::Io(error) => Self::Io(error),
        }
    }
}

impl ErrorCode for GitError {
    fn code(&self) -> &'static str {
        match self {
            Self::Timeout => "git_timeout",
            Self::Failed { .. } => "git_failed",
            Self::Io(_) => "git_io",
        }
    }
}
