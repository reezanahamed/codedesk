//! Errors from terminal sessions.

use core_common::{ErrorCode, SessionId};
use thiserror::Error;

/// Something went wrong starting or talking to a terminal session.
#[derive(Debug, Error)]
pub enum PtyError {
    /// The terminal (PTY) or the shell could not be started.
    #[error("couldn't start the terminal: {0}")]
    Spawn(String),
    /// No running session has this id (it may have exited already).
    #[error("no terminal session {0}")]
    NotFound(SessionId),
    /// The session has ended, so it can't take input any more.
    #[error("the terminal session has ended")]
    Closed,
    /// Columns or rows outside `1..=PTY_MAX_DIMENSION`.
    #[error("invalid terminal size {cols}×{rows}")]
    InvalidSize {
        /// Requested columns.
        cols: u16,
        /// Requested rows.
        rows: u16,
    },
    /// Resizing or signalling the session failed at the OS level.
    #[error("terminal I/O failed: {0}")]
    Io(String),
}

impl ErrorCode for PtyError {
    fn code(&self) -> &'static str {
        match self {
            Self::Spawn(_) => "pty_spawn_failed",
            Self::NotFound(_) => "pty_not_found",
            Self::Closed => "pty_closed",
            Self::InvalidSize { .. } => "pty_invalid_size",
            Self::Io(_) => "pty_io",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(PtyError::Spawn("x".into()).code(), "pty_spawn_failed");
        assert_eq!(PtyError::NotFound(SessionId::new()).code(), "pty_not_found");
        assert_eq!(PtyError::Closed.code(), "pty_closed");
        assert_eq!(
            PtyError::InvalidSize { cols: 0, rows: 1 }.code(),
            "pty_invalid_size"
        );
        assert_eq!(PtyError::Io("x".into()).code(), "pty_io");
    }
}
