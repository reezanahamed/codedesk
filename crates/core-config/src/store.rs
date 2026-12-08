//! `StateStore`: a small JSON key → value file for app state (layout now;
//! tabs, recent folders and hosts later). Not for secrets — those go to the
//! OS keychain.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use core_common::limits::{CONFIG_KEY_MAX_LEN, CONFIG_VALUE_MAX_BYTES};
use core_common::write_atomic;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ConfigError;

/// File name of the state file inside the app config folder.
pub const STATE_FILE_NAME: &str = "state.json";
/// A state file that can't be read is moved here (kept for debugging) and the
/// app starts with empty state instead of failing to start.
pub const CORRUPT_STATE_FILE_NAME: &str = "state.json.corrupt";
/// Current schema version of the file. Phase 11 adds migrations when it changes.
pub const STATE_SCHEMA_VERSION: u32 = 1;

/// On-disk shape of `state.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    version: u32,
    values: BTreeMap<String, Value>,
}

/// Thread-safe JSON state store backed by one file.
#[derive(Debug)]
pub struct StateStore {
    path: PathBuf,
    values: Mutex<BTreeMap<String, Value>>,
}

impl StateStore {
    /// Opens (or prepares) `state.json` in `dir`. A missing file means empty
    /// state. A broken file is moved aside to `state.json.corrupt`.
    pub fn open(dir: &Path) -> Result<Self, ConfigError> {
        let path = dir.join(STATE_FILE_NAME);
        let values = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<StateFile>(&bytes) {
                Ok(file) => file.values,
                Err(error) => {
                    tracing::warn!(%error, "state file is broken; starting with empty state");
                    fs::rename(&path, dir.join(CORRUPT_STATE_FILE_NAME))?;
                    BTreeMap::new()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            path,
            values: Mutex::new(values),
        })
    }

    /// Path of the backing file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The value stored under `key`, if any.
    pub fn get(&self, key: &str) -> Result<Option<Value>, ConfigError> {
        validate_key(key)?;
        Ok(self.lock().get(key).cloned())
    }

    /// Stores `value` under `key` and writes the file right away.
    pub fn set(&self, key: &str, value: Value) -> Result<(), ConfigError> {
        self.update(key, |_| Ok(value))
    }

    /// Replaces the value under `key` by `change(old value)` and writes the file.
    /// Nobody else can change the state in between, so `change` must be quick.
    pub fn update(
        &self,
        key: &str,
        change: impl FnOnce(Option<&Value>) -> Result<Value, ConfigError>,
    ) -> Result<(), ConfigError> {
        validate_key(key)?;
        let mut values = self.lock();
        let value = change(values.get(key))?;
        let size = serde_json::to_vec(&value)?.len();
        if size > CONFIG_VALUE_MAX_BYTES {
            return Err(ConfigError::ValueTooLarge {
                key: key.to_owned(),
                size,
                max: CONFIG_VALUE_MAX_BYTES,
            });
        }
        let old = values.insert(key.to_owned(), value);
        let written = self.write(&values);
        if written.is_err() {
            // Not saved: keep what the file has, so the next change writes again.
            match old {
                Some(old) => values.insert(key.to_owned(), old),
                None => values.remove(key),
            };
        }
        written
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Value>> {
        // A panic while holding the lock can't leave the map half-updated
        // (insert is the only mutation), so the data is still usable.
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, values: &BTreeMap<String, Value>) -> Result<(), ConfigError> {
        let file = StateFile {
            version: STATE_SCHEMA_VERSION,
            values: values.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&file)?;
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        write_atomic(&self.path, &bytes)?;
        Ok(())
    }
}

/// A list kept under one key; a missing or broken one (an older app, a hand
/// edit) is empty. `what` names it in the log.
pub(crate) fn list_or_empty<T: serde::de::DeserializeOwned>(
    value: Option<&Value>,
    what: &str,
) -> Vec<T> {
    let Some(value) = value else {
        return Vec::new();
    };
    Vec::<T>::deserialize(value).unwrap_or_else(|error| {
        tracing::warn!(%error, "the {what} list is invalid; ignoring it");
        Vec::new()
    })
}

/// Keys are short and simple so they are safe in logs and file contents.
fn validate_key(key: &str) -> Result<(), ConfigError> {
    let valid = !key.is_empty()
        && key.len() <= CONFIG_KEY_MAX_LEN
        && key.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')
        });
    if valid {
        Ok(())
    } else {
        Err(ConfigError::InvalidKey(key.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_common::ErrorCode;
    use serde_json::json;

    #[test]
    fn missing_file_means_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        assert_eq!(store.get("layout").unwrap(), None);
    }

    #[test]
    fn set_then_get_and_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        store.set("layout", json!({ "sidebarWidth": 300 })).unwrap();
        assert_eq!(
            store.get("layout").unwrap(),
            Some(json!({ "sidebarWidth": 300 }))
        );

        let reopened = StateStore::open(dir.path()).unwrap();
        assert_eq!(
            reopened.get("layout").unwrap(),
            Some(json!({ "sidebarWidth": 300 }))
        );
    }

    /// Disk full for a moment: the value that wasn't saved is not kept either.
    #[cfg(unix)]
    #[test]
    fn a_failed_write_keeps_the_saved_value() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        store.set("last", json!("/a")).unwrap();
        let mode = |bits| fs::set_permissions(dir.path(), fs::Permissions::from_mode(bits));
        mode(0o500).unwrap();
        let failed = store.set("last", json!("/b"));
        let failed_new = store.set("other", json!(1));
        mode(0o700).unwrap();
        assert!(failed.is_err() && failed_new.is_err());
        assert_eq!(store.get("last").unwrap(), Some(json!("/a")));
        assert_eq!(store.get("other").unwrap(), None);
    }

    #[test]
    fn a_missing_or_broken_list_is_empty() {
        let list: Vec<u32> = list_or_empty(Some(&json!([1, 2])), "test");
        assert_eq!(list, [1, 2]);
        assert!(list_or_empty::<u32>(None, "test").is_empty());
        assert!(list_or_empty::<u32>(Some(&json!({ "a": 1 })), "test").is_empty());
        assert!(list_or_empty::<u32>(Some(&json!(["x"])), "test").is_empty());
    }

    #[test]
    fn file_has_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        store.set("a", json!(1)).unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["version"], json!(STATE_SCHEMA_VERSION));
        assert_eq!(file["values"]["a"], json!(1));
        assert!(fs::read_dir(dir.path()).unwrap().count() == 1);
    }

    #[test]
    fn creates_missing_folder_on_write() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a/b");
        let store = StateStore::open(&nested).unwrap();
        store.set("k", json!(true)).unwrap();
        assert!(nested.join(STATE_FILE_NAME).exists());
    }

    #[test]
    fn broken_file_is_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(STATE_FILE_NAME), b"{ not json").unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        assert_eq!(store.get("layout").unwrap(), None);
        assert!(dir.path().join(CORRUPT_STATE_FILE_NAME).exists());
        assert!(!dir.path().join(STATE_FILE_NAME).exists());
    }

    #[test]
    fn rejects_bad_keys() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let too_long = "a".repeat(CONFIG_KEY_MAX_LEN + 1);
        for key in ["", "Layout", "../x", "a b", too_long.as_str()] {
            let error = store.get(key).unwrap_err();
            assert_eq!(error.code(), "config_invalid_key", "key {key:?}");
        }
        assert!(store.get("ui.layout_v1-x").is_ok());
    }

    #[test]
    fn rejects_huge_values() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let big = Value::String("x".repeat(CONFIG_VALUE_MAX_BYTES));
        let error = store.set("big", big).unwrap_err();
        assert_eq!(error.code(), "config_value_too_large");
        assert_eq!(store.get("big").unwrap(), None);
    }
}
