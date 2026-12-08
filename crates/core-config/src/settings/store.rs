//! `SettingsStore`: the settings in memory, saved to and reloaded from
//! `settings.json`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use core_common::write_atomic;
use serde::Serialize;
use serde_json::Value;

use super::load::{self, Loaded, SettingsWarning, WarningKind};
use super::{
    BACKUP_SETTINGS_FILE_NAME, CORRUPT_SETTINGS_FILE_NAME, HelperPolicy, SETTINGS_FILE_NAME,
    SETTINGS_SCHEMA_VERSION, Settings,
};
use crate::error::ConfigError;
use crate::store::StateStore;

/// Where `state.json` kept the helper setting before `settings.json` existed
/// (decision #185). Read once, when the settings file is created.
pub const LEGACY_HELPER_POLICY_KEY: &str = "ssh_helper_policy";

/// The settings and what was wrong with the file, as the window gets them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    /// The settings in use.
    pub settings: Settings,
    /// Problems in the file as it is on disk now; empty when it is fine.
    pub warnings: Vec<SettingsWarning>,
    /// The file, for "Open settings file".
    pub path: PathBuf,
}

/// On-disk shape: the version first, then the sections.
#[derive(Serialize)]
struct SettingsFile<'a> {
    version: u32,
    #[serde(flatten)]
    settings: &'a Settings,
}

/// Thread-safe settings backed by one file.
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    inner: Mutex<Inner>,
}

#[derive(Debug)]
struct Inner {
    settings: Settings,
    warnings: Vec<SettingsWarning>,
    /// The file's bytes when we last read or wrote it: a change event with
    /// the same bytes (our own write) is not a change.
    on_disk: Option<Vec<u8>>,
    /// The file on disk is not JSON: move it aside before writing over it.
    broken: bool,
}

impl SettingsStore {
    /// Opens `settings.json` in `dir`. A missing file is created with the
    /// defaults (and the helper setting `legacy` still had). A broken file
    /// gives the defaults and a warning; it is left alone until a setting changes.
    ///
    /// # Errors
    /// [`ConfigError::Io`] when the file exists but can't be read.
    pub fn open(dir: &Path, legacy: &StateStore) -> Result<Self, ConfigError> {
        let path = dir.join(SETTINGS_FILE_NAME);
        let inner = match fs::read(&path) {
            Ok(bytes) => {
                let (settings, warnings, broken) = match load::parse(&bytes) {
                    Some(Loaded { settings, warnings }) => (settings, warnings, false),
                    None => {
                        tracing::warn!("settings file is broken; using the defaults");
                        (
                            Settings::default(),
                            vec![SettingsWarning::broken_file()],
                            true,
                        )
                    }
                };
                Inner {
                    settings,
                    warnings,
                    on_disk: Some(bytes),
                    broken,
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Inner {
                settings: imported(legacy),
                warnings: Vec::new(),
                on_disk: None,
                broken: false,
            },
            Err(error) => return Err(error.into()),
        };
        let store = Self {
            path,
            inner: Mutex::new(inner),
        };
        let mut inner = store.lock();
        if inner.on_disk.is_none() {
            // Without the file "Open settings file" would show nothing. Not
            // fatal: the settings still work, they just aren't saved.
            if let Err(error) = store.write(&mut inner) {
                tracing::warn!(%error, "couldn't create the settings file");
            }
        }
        drop(inner);
        Ok(store)
    }

    /// Path of the backing file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The settings in use now.
    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// The settings with the file's warnings and path.
    pub fn snapshot(&self) -> SettingsSnapshot {
        let inner = self.lock();
        self.snapshot_of(&inner)
    }

    /// Changes one setting (`section.key`, as in the file) and saves the file.
    ///
    /// # Errors
    /// [`ConfigError::InvalidSetting`] for an unknown setting or a value of the
    /// wrong type or out of range (nothing changes); [`ConfigError::Io`] when
    /// the file can't be written (the new value is used anyway).
    pub fn set(&self, key: &str, value: Value) -> Result<SettingsSnapshot, ConfigError> {
        let mut inner = self.lock();
        let changed = load::with_value(&inner.settings, key, value)
            .ok_or_else(|| ConfigError::InvalidSetting(key.to_owned()))?;
        inner.settings = changed;
        self.write(&mut inner)?;
        Ok(self.snapshot_of(&inner))
    }

    /// Writes the settings in use when there is no file yet (nothing was ever
    /// changed), so the file can be opened in an editor (12.24). An existing
    /// file, even a broken one, is left as it is.
    ///
    /// # Errors
    /// [`ConfigError::Io`] when the file can't be written.
    pub fn ensure_file(&self) -> Result<(), ConfigError> {
        let mut inner = self.lock();
        if self.path.try_exists()? {
            return Ok(());
        }
        self.write(&mut inner)
    }

    /// Reads the file again after it changed on disk. `None` when nothing
    /// changed (our own write, or the file was deleted: the settings stay).
    /// A file that is broken now keeps the current settings and reports it:
    /// a typo while editing must not reset everything.
    ///
    /// # Errors
    /// [`ConfigError::Io`] when the file can't be read.
    pub fn reload(&self) -> Result<Option<SettingsSnapshot>, ConfigError> {
        // Read while holding the lock: a `set` in between would else be undone
        // by the older bytes (review v0.6.0 #2).
        let mut inner = self.lock();
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if inner.on_disk.as_deref() == Some(bytes.as_slice()) {
            return Ok(None);
        }
        match load::parse(&bytes) {
            Some(Loaded { settings, warnings }) => {
                inner.settings = settings;
                inner.warnings = warnings;
                inner.broken = false;
            }
            None => {
                tracing::warn!("settings file is broken; keeping the settings in use");
                inner.warnings = vec![SettingsWarning::broken_file()];
                inner.broken = true;
            }
        }
        inner.on_disk = Some(bytes);
        Ok(Some(self.snapshot_of(&inner)))
    }

    fn snapshot_of(&self, inner: &Inner) -> SettingsSnapshot {
        SettingsSnapshot {
            settings: inner.settings.clone(),
            warnings: inner.warnings.clone(),
            path: self.path.clone(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Every change replaces whole fields, so the data is usable after a panic.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Saves the settings in use. The written file has no problems, so the
    /// warnings go away. A newer version's file is never written over; a file
    /// with wrong or unknown settings is copied to the backup first.
    fn write(&self, inner: &mut Inner) -> Result<(), ConfigError> {
        let has = |kind| inner.warnings.iter().any(|warning| warning.kind == kind);
        if has(WarningKind::NewerVersion) {
            return Err(ConfigError::NewerSettings);
        }
        let typed_by_hand = has(WarningKind::InvalidValue) || has(WarningKind::UnknownSetting);
        let file = SettingsFile {
            version: SETTINGS_SCHEMA_VERSION,
            settings: &inner.settings,
        };
        let mut bytes = serde_json::to_vec_pretty(&file)?;
        bytes.push(b'\n');
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        if inner.broken {
            // The user may have deleted the broken file meanwhile (#3).
            match fs::rename(&self.path, dir.join(CORRUPT_SETTINGS_FILE_NAME)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => inner.broken = false,
            }
        }
        if typed_by_hand && let Some(old) = &inner.on_disk {
            write_atomic(&dir.join(BACKUP_SETTINGS_FILE_NAME), old)?;
        }
        write_atomic(&self.path, &bytes)?;
        inner.on_disk = Some(bytes);
        inner.warnings.clear();
        Ok(())
    }
}

/// Defaults, with what `state.json` still knows from before.
fn imported(legacy: &StateStore) -> Settings {
    let mut settings = Settings::default();
    let saved = legacy.get(LEGACY_HELPER_POLICY_KEY).ok().flatten();
    if let Some(policy) = saved.and_then(|value| serde_json::from_value::<HelperPolicy>(value).ok())
    {
        settings.ssh.helper_policy = policy;
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CursorStyle, WarningKind};
    use core_common::ErrorCode;
    use serde_json::json;

    fn open(dir: &Path) -> SettingsStore {
        let legacy = StateStore::open(&dir.join("state")).unwrap();
        SettingsStore::open(dir, &legacy).unwrap()
    }

    fn file_json(store: &SettingsStore) -> Value {
        serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap()
    }

    #[test]
    fn missing_file_is_created_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        let snapshot = store.snapshot();
        assert_eq!(snapshot.settings, Settings::default());
        assert!(snapshot.warnings.is_empty());
        assert_eq!(snapshot.path, dir.path().join(SETTINGS_FILE_NAME));
        let file = file_json(&store);
        assert_eq!(file["version"], json!(SETTINGS_SCHEMA_VERSION));
        assert_eq!(file["terminal"]["fontSize"], json!(13));
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.starts_with("{\n  \"version\": 1,"), "{text}");
    }

    #[test]
    fn ensure_file_writes_a_deleted_file_again_and_keeps_an_existing_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        fs::remove_file(store.path()).unwrap();
        store.ensure_file().unwrap();
        assert_eq!(file_json(&store)["terminal"]["fontSize"], json!(13));
        fs::write(store.path(), "{ broken").unwrap();
        store.ensure_file().unwrap();
        assert_eq!(fs::read_to_string(store.path()).unwrap(), "{ broken");
    }

    #[test]
    fn set_saves_and_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        let snapshot = store.set("terminal.cursorStyle", json!("bar")).unwrap();
        assert_eq!(snapshot.settings.terminal.cursor_style, CursorStyle::Bar);
        assert_eq!(file_json(&store)["terminal"]["cursorStyle"], json!("bar"));
        let reopened = open(dir.path());
        assert_eq!(reopened.settings().terminal.cursor_style, CursorStyle::Bar);
    }

    #[test]
    fn set_refuses_unknown_or_bad_values() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        for (key, value) in [
            ("terminal.fontSize", json!(4)),
            ("terminal.fontSize", json!(null)),
            ("terminal.zoom", json!(2)),
            ("look", json!({ "accent": "blue" })),
        ] {
            let error = store.set(key, value).unwrap_err();
            assert_eq!(error.code(), "config_invalid_setting", "{key}");
        }
        assert_eq!(store.settings(), Settings::default());
    }

    #[test]
    fn broken_file_gives_defaults_and_is_kept_until_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        fs::write(&path, b"{ \"terminal\": { \"fontSize\": 20 ").unwrap();
        let store = open(dir.path());
        let snapshot = store.snapshot();
        assert_eq!(snapshot.settings, Settings::default());
        assert_eq!(snapshot.warnings, [SettingsWarning::broken_file()]);
        assert_eq!(
            fs::read(&path).unwrap(),
            b"{ \"terminal\": { \"fontSize\": 20 "
        );

        let snapshot = store.set("notifications.sound", json!(true)).unwrap();
        assert!(snapshot.warnings.is_empty());
        assert!(snapshot.settings.notifications.sound);
        let corrupt = fs::read(dir.path().join(CORRUPT_SETTINGS_FILE_NAME)).unwrap();
        assert_eq!(corrupt, b"{ \"terminal\": { \"fontSize\": 20 ");
        assert_eq!(file_json(&store)["notifications"]["sound"], json!(true));
    }

    #[test]
    fn invalid_values_in_the_file_are_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let file = json!({ "version": 1, "terminal": { "fontSize": 50, "gpu": false } });
        fs::write(dir.path().join(SETTINGS_FILE_NAME), file.to_string()).unwrap();
        let snapshot = open(dir.path()).snapshot();
        assert!(!snapshot.settings.terminal.gpu);
        assert_eq!(snapshot.warnings.len(), 1);
        assert_eq!(snapshot.warnings[0].kind, WarningKind::InvalidValue);
    }

    #[test]
    fn a_file_with_wrong_settings_is_backed_up_before_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let typed = br#"{ "version": 1, "terminal": { "fontSize": 30 }, "myOwn": 1 }"#;
        fs::write(dir.path().join(SETTINGS_FILE_NAME), typed).unwrap();
        let store = open(dir.path());
        store.set("terminal.gpu", json!(false)).unwrap();
        let backup = fs::read(dir.path().join(BACKUP_SETTINGS_FILE_NAME)).unwrap();
        assert_eq!(backup, typed);
        // The next change has nothing to keep: the backup stays as it was.
        store.set("terminal.gpu", json!(true)).unwrap();
        let backup = fs::read(dir.path().join(BACKUP_SETTINGS_FILE_NAME)).unwrap();
        assert_eq!(backup, typed);
    }

    #[test]
    fn a_newer_versions_file_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let newer = br#"{ "version": 99, "terminal": { "fontSize": 15 }, "future": true }"#;
        let path = dir.path().join(SETTINGS_FILE_NAME);
        fs::write(&path, newer).unwrap();
        let store = open(dir.path());
        let error = store.set("terminal.fontSize", json!(16)).unwrap_err();
        assert_eq!(error.code(), "config_settings_newer");
        assert_eq!(store.settings().terminal.font_size, 16, "used anyway");
        assert_eq!(fs::read(&path).unwrap(), newer);
    }

    #[test]
    fn reload_ignores_own_writes_and_applies_manual_edits() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        assert_eq!(store.reload().unwrap(), None);
        store.set("terminal.fontSize", json!(15)).unwrap();
        assert_eq!(store.reload().unwrap(), None);

        let edited =
            json!({ "version": 1, "terminal": { "fontSize": 18 }, "look": { "accent": "green" } });
        fs::write(store.path(), edited.to_string()).unwrap();
        let snapshot = store.reload().unwrap().unwrap();
        assert_eq!(snapshot.settings.terminal.font_size, 18);
        assert_eq!(
            snapshot.settings.look.accent,
            crate::settings::Accent::Green
        );
        assert_eq!(store.reload().unwrap(), None);
    }

    #[test]
    fn reload_of_a_broken_edit_keeps_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        store.set("terminal.fontSize", json!(17)).unwrap();
        fs::write(store.path(), b"{ \"terminal\": { \"fontSize\": 18, } }").unwrap();
        let snapshot = store.reload().unwrap().unwrap();
        assert_eq!(snapshot.settings.terminal.font_size, 17);
        assert_eq!(snapshot.warnings, [SettingsWarning::broken_file()]);

        fs::write(store.path(), b"{ \"terminal\": { \"fontSize\": 18 } }").unwrap();
        let snapshot = store.reload().unwrap().unwrap();
        assert_eq!(snapshot.settings.terminal.font_size, 18);
        assert!(snapshot.warnings.is_empty());
    }

    #[test]
    fn a_deleted_broken_file_does_not_block_saving() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        fs::write(store.path(), b"{ broken").unwrap();
        assert!(store.reload().unwrap().is_some());
        fs::remove_file(store.path()).unwrap();
        assert_eq!(store.reload().unwrap(), None);
        store.set("terminal.fontSize", json!(16)).unwrap();
        assert_eq!(file_json(&store)["terminal"]["fontSize"], 16);
    }

    #[test]
    fn reload_never_undoes_a_change_made_at_the_same_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(open(dir.path()));
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reloader = {
            let (store, done) = (store.clone(), done.clone());
            std::thread::spawn(move || {
                let mut undone = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    // Every write is our own: a reload must never see a change.
                    if store.reload().unwrap().is_some() {
                        undone += 1;
                    }
                }
                undone
            })
        };
        for size in (0..300).map(|i| 10 + i % 10) {
            store.set("terminal.fontSize", json!(size)).unwrap();
            assert_eq!(store.settings().terminal.font_size, size);
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(reloader.join().unwrap(), 0);
    }

    #[test]
    fn deleted_file_keeps_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(dir.path());
        store.set("terminal.fontSize", json!(19)).unwrap();
        fs::remove_file(store.path()).unwrap();
        assert_eq!(store.reload().unwrap(), None);
        assert_eq!(store.settings().terminal.font_size, 19);
    }

    #[test]
    fn helper_setting_comes_over_from_state_json_once() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = StateStore::open(&dir.path().join("state")).unwrap();
        legacy
            .set(LEGACY_HELPER_POLICY_KEY, json!("never"))
            .unwrap();
        let store = SettingsStore::open(dir.path(), &legacy).unwrap();
        assert_eq!(store.settings().ssh.helper_policy, HelperPolicy::Never);

        // The file exists now: what state.json says no longer counts.
        store.set("ssh.helperPolicy", json!("always")).unwrap();
        let reopened = SettingsStore::open(dir.path(), &legacy).unwrap();
        assert_eq!(reopened.settings().ssh.helper_policy, HelperPolicy::Always);
    }

    #[test]
    fn unknown_legacy_value_means_ask() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = StateStore::open(&dir.path().join("state")).unwrap();
        legacy.set(LEGACY_HELPER_POLICY_KEY, json!("yes!")).unwrap();
        let store = SettingsStore::open(dir.path(), &legacy).unwrap();
        assert_eq!(store.settings().ssh.helper_policy, HelperPolicy::Ask);
    }
}
