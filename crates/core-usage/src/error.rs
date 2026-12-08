//! Errors from connecting Claude usage and reading its context.

use core_common::ErrorCode;
use thiserror::Error;

/// An action failed. Messages never hold setting values (they
/// can contain secrets). The Claude settings file is untouched in every case.
#[derive(Debug, Error)]
pub enum UsageError {
    /// The settings file isn't valid JSON (or far too big).
    #[error(
        "Claude's settings file can't be read as JSON, so nothing was changed. Check ~/.claude/settings.json"
    )]
    BrokenSettings,

    /// The current status line setting is of a kind the app can't keep working.
    #[error(
        "Claude's status line setting has an unknown form, so nothing was changed. Check \"statusLine\" in ~/.claude/settings.json"
    )]
    UnsupportedStatusLine,

    /// The settings file kept changing while the app connected.
    #[error("Claude's settings file kept changing, so nothing was changed. Try again.")]
    SettingsBusy,

    /// Reading or writing a file failed.
    #[error("could not access a file: {0}")]
    Io(#[from] std::io::Error),

    /// The app's own note about the connection couldn't be written.
    #[error("could not encode the connection: {0}")]
    Json(#[from] serde_json::Error),

    /// The full context list can't be read; the app then shows the totals only.
    #[error("the context list couldn't be read: {0}")]
    Context(String),
}

impl ErrorCode for UsageError {
    fn code(&self) -> &'static str {
        match self {
            Self::BrokenSettings => "usage_broken_settings",
            Self::UnsupportedStatusLine => "usage_unsupported_status_line",
            Self::SettingsBusy => "usage_settings_busy",
            Self::Io(_) => "usage_io",
            Self::Json(_) => "usage_json",
            Self::Context(_) => "usage_context",
        }
    }
}
