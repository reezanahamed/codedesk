//! The one error type every Tauri command returns.

use core_common::ErrorCode;
use serde::Serialize;

/// Error sent to the frontend as `{ code, message }` (`AppError` in
/// `src/lib/ipc/types.ts`). `code` is stable and machine-readable; `message` is
/// plain English for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{code}: {message}")]
pub struct AppError {
    /// Stable `snake_case` code, e.g. `"invalid_id"`.
    pub code: String,
    /// Human-readable message.
    pub message: String,
}

/// Code for errors that have no more specific code.
pub const INTERNAL_ERROR_CODE: &str = "internal";

impl AppError {
    /// An error with no more specific code.
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: INTERNAL_ERROR_CODE.to_owned(),
            message: message.into(),
        }
    }
}

/// Any crate error with a code converts with `?`.
impl<E: ErrorCode> From<E> for AppError {
    fn from(error: E) -> Self {
        Self {
            code: error.code().to_owned(),
            message: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_common::{CommonError, TabId};

    #[test]
    fn serializes_as_code_and_message() {
        let json = serde_json::to_value(AppError::internal("boom")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "internal", "message": "boom" })
        );
    }

    #[test]
    fn converts_from_crate_errors() {
        let error: CommonError = "nope".parse::<TabId>().unwrap_err();
        let app_error = AppError::from(error);
        assert_eq!(app_error.code, "invalid_id");
        assert_eq!(app_error.message, "invalid TabId: \"nope\"");
    }
}
