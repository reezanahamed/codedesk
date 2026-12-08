//! Errors from the state and settings stores.

use core_common::ErrorCode;
use thiserror::Error;

/// Something went wrong reading or writing app state.
///
/// Messages never include stored values (they could hold paths the user
/// considers private); only keys, sizes and the OS error.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The key is empty, too long or has characters outside `a-z 0-9 _ . -`.
    #[error("invalid state key: {0:?}")]
    InvalidKey(String),

    /// The value is bigger than `CONFIG_VALUE_MAX_BYTES` once serialized.
    #[error("value for {key:?} is too large ({size} bytes, max {max})")]
    ValueTooLarge {
        /// The key that was being written.
        key: String,
        /// Serialized size of the rejected value.
        size: usize,
        /// The allowed maximum.
        max: usize,
    },

    /// A folder path is relative, missing, not a folder or not UTF-8. The path
    /// itself is left out of the message (see above).
    #[error("the folder doesn't exist")]
    NotAFolder,

    /// No such setting, or the value has the wrong type or is out of range.
    #[error("invalid value for setting {0:?}")]
    InvalidSetting(String),

    /// `settings.json` was written by a newer version of the app: writing it
    /// would lose its settings. The change is used until the app closes.
    #[error(
        "the settings file is from a newer version of the app: the change works until you close the app, but it isn't saved"
    )]
    NewerSettings,

    /// Reading or writing the state file failed.
    #[error("could not access the state file: {0}")]
    Io(#[from] std::io::Error),

    /// The value could not be turned into JSON.
    #[error("could not encode state: {0}")]
    Json(#[from] serde_json::Error),
}

impl ErrorCode for ConfigError {
    fn code(&self) -> &'static str {
        match self {
            Self::InvalidKey(_) => "config_invalid_key",
            Self::ValueTooLarge { .. } => "config_value_too_large",
            Self::NotAFolder => "config_not_a_folder",
            Self::InvalidSetting(_) => "config_invalid_setting",
            Self::NewerSettings => "config_settings_newer",
            Self::Io(_) => "config_io",
            Self::Json(_) => "config_json",
        }
    }
}
