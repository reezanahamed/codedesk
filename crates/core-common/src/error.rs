//! Base error types shared by all crates.

use thiserror::Error;

/// A stable, machine-readable error code (e.g. `"invalid_id"`).
///
/// Every crate's error enum implements this. The Tauri layer turns any such error
/// into one `AppError { code, message }` for the frontend, so the UI can react to
/// the code and show the message.
pub trait ErrorCode: std::error::Error {
    /// Short `snake_case` code. Must stay stable: the frontend may match on it.
    fn code(&self) -> &'static str;
}

/// Errors from the shared types in this crate.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CommonError {
    /// A string could not be parsed as an ID (IDs are UUIDs).
    #[error("invalid {kind}: {value:?}")]
    InvalidId {
        /// Which ID type was expected, e.g. `"SessionId"`.
        kind: &'static str,
        /// The text that failed to parse.
        value: String,
    },
}

impl ErrorCode for CommonError {
    fn code(&self) -> &'static str {
        match self {
            Self::InvalidId { .. } => "invalid_id",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_id_has_stable_code_and_message() {
        let error = CommonError::InvalidId {
            kind: "TabId",
            value: "x".into(),
        };
        assert_eq!(error.code(), "invalid_id");
        assert_eq!(error.to_string(), "invalid TabId: \"x\"");
    }
}
