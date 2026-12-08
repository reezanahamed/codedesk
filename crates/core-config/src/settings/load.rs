//! Reading `settings.json`: migrations, then every setting on its own.
//!
//! A person may have edited the file, so one bad value must not cost all the
//! others: each setting the file has is taken only if the result is still
//! valid; otherwise the setting keeps its default and a warning says why.

use serde::Serialize;
use serde_json::{Map, Value};

use super::{SETTINGS_SCHEMA_VERSION, Settings};

/// Name of the version field at the top of the file.
const VERSION_KEY: &str = "version";

/// Changes a file of one version into the next one (in place).
type Migration = fn(&mut Map<String, Value>);

/// `MIGRATIONS[i]` turns a version `i + 1` file into version `i + 2`, so its
/// length is always `SETTINGS_SCHEMA_VERSION - 1`. None yet: v1 is the first.
const MIGRATIONS: &[Migration] = &[];

/// Something in the file that was not used as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsWarning {
    /// What was wrong.
    pub kind: WarningKind,
    /// The setting as `section.key` (or a section, or `version`); `None` for
    /// the whole file.
    pub key: Option<String>,
}

/// What a [`SettingsWarning`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WarningKind {
    /// Not JSON, or not an object: nothing in it was used.
    BrokenFile,
    /// Wrong type or out of range: the setting keeps its previous value.
    InvalidValue,
    /// A name this version doesn't know: ignored.
    UnknownSetting,
    /// Written by a newer version of the app: only the known settings are used.
    NewerVersion,
}

impl SettingsWarning {
    fn new(kind: WarningKind, key: impl Into<String>) -> Self {
        Self {
            kind,
            key: Some(key.into()),
        }
    }

    /// The whole file couldn't be read.
    pub(crate) fn broken_file() -> Self {
        Self {
            kind: WarningKind::BrokenFile,
            key: None,
        }
    }
}

/// The settings found in a file, and what was wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Loaded {
    pub settings: Settings,
    pub warnings: Vec<SettingsWarning>,
}

/// Reads the file's text. `None` when it isn't a JSON object at all.
pub(crate) fn parse(bytes: &[u8]) -> Option<Loaded> {
    let Ok(Value::Object(mut file)) = serde_json::from_slice::<Value>(bytes) else {
        return None;
    };
    let mut warnings = Vec::new();
    let version = read_version(&file, &mut warnings);
    migrate(&mut file, version, MIGRATIONS);
    let settings = merge(&Settings::default(), &file, &mut warnings);
    Some(Loaded { settings, warnings })
}

/// The file's schema version. Missing (a file written by hand) or unreadable
/// counts as the current one.
fn read_version(file: &Map<String, Value>, warnings: &mut Vec<SettingsWarning>) -> u32 {
    let Some(value) = file.get(VERSION_KEY) else {
        return SETTINGS_SCHEMA_VERSION;
    };
    match value.as_u64().and_then(|v| u32::try_from(v).ok()) {
        Some(version) if version > SETTINGS_SCHEMA_VERSION => {
            warnings.push(SettingsWarning::new(WarningKind::NewerVersion, VERSION_KEY));
            version
        }
        Some(version) if version >= 1 => version,
        _ => {
            warnings.push(SettingsWarning::new(WarningKind::InvalidValue, VERSION_KEY));
            SETTINGS_SCHEMA_VERSION
        }
    }
}

/// Runs the migrations from `version` up to the newest one. A newer file is
/// left as it is.
fn migrate(file: &mut Map<String, Value>, version: u32, migrations: &[Migration]) {
    let from = usize::try_from(version.saturating_sub(1)).unwrap_or(usize::MAX);
    for migration in migrations.iter().skip(from) {
        migration(file);
    }
}

/// `base` with every valid setting of `file` applied.
fn merge(
    base: &Settings,
    file: &Map<String, Value>,
    warnings: &mut Vec<SettingsWarning>,
) -> Settings {
    let known = to_object(base);
    let mut settings = base.clone();
    for (section, values) in file {
        if section == VERSION_KEY {
            continue;
        }
        let Some(Value::Object(known_keys)) = known.get(section) else {
            warnings.push(SettingsWarning::new(WarningKind::UnknownSetting, section));
            continue;
        };
        let Value::Object(values) = values else {
            warnings.push(SettingsWarning::new(WarningKind::InvalidValue, section));
            continue;
        };
        for (key, value) in values {
            let path = format!("{section}.{key}");
            if !known_keys.contains_key(key) {
                warnings.push(SettingsWarning::new(WarningKind::UnknownSetting, path));
                continue;
            }
            match with_value(&settings, &path, value.clone()) {
                Some(changed) => settings = changed,
                None => warnings.push(SettingsWarning::new(WarningKind::InvalidValue, path)),
            }
        }
    }
    settings
}

/// `settings` with the setting `section.key` set to `value`. `None` if there is
/// no such setting, or the value has the wrong type or is out of range.
pub(crate) fn with_value(settings: &Settings, key: &str, value: Value) -> Option<Settings> {
    let (section, name) = key.split_once('.')?;
    let mut object = to_object(settings);
    let slot = object.get_mut(section)?.as_object_mut()?.get_mut(name)?;
    *slot = value;
    let changed: Settings = serde_json::from_value(Value::Object(object)).ok()?;
    changed.check().ok()?;
    Some(changed)
}

/// The settings as a JSON object with every key present.
fn to_object(settings: &Settings) -> Map<String, Value> {
    match serde_json::to_value(settings) {
        Ok(Value::Object(object)) => object,
        // A struct of plain fields always serializes to an object.
        _ => Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CursorStyle, FONT_SIZE_DEFAULT, HelperPolicy};
    use serde_json::json;

    fn load(value: &Value) -> Loaded {
        parse(value.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn empty_object_gives_defaults() {
        let loaded = load(&json!({}));
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn missing_settings_keep_their_defaults() {
        let loaded = load(&json!({ "version": 1, "terminal": { "fontSize": 16 } }));
        assert_eq!(loaded.settings.terminal.font_size, 16);
        assert_eq!(loaded.settings.terminal.cursor_style, CursorStyle::Block);
        assert_eq!(loaded.settings.shell, Settings::default().shell);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn a_bad_value_resets_only_that_setting() {
        let loaded = load(&json!({
            "terminal": { "fontSize": 99, "cursorStyle": "bar", "scrollback": "lots", "gpu": false },
            "ssh": { "helperPolicy": "sometimes" },
            "look": { "accent": "blue" }
        }));
        let settings = &loaded.settings;
        assert_eq!(settings.terminal.font_size, FONT_SIZE_DEFAULT);
        assert_eq!(settings.terminal.cursor_style, CursorStyle::Bar);
        assert!(!settings.terminal.gpu);
        assert_eq!(settings.ssh.helper_policy, HelperPolicy::Ask);
        assert_eq!(settings.look.accent, crate::settings::Accent::Blue);
        let invalid: Vec<_> = loaded
            .warnings
            .iter()
            .map(|w| (w.kind, w.key.as_deref().unwrap()))
            .collect();
        assert_eq!(
            invalid,
            [
                (WarningKind::InvalidValue, "ssh.helperPolicy"),
                (WarningKind::InvalidValue, "terminal.fontSize"),
                (WarningKind::InvalidValue, "terminal.scrollback"),
            ]
        );
    }

    #[test]
    fn unknown_names_and_wrong_shapes_are_reported() {
        let loaded = load(&json!({
            "colors": {},
            "terminal": { "fontSize": 14, "ligatures": true },
            "shell": "zsh"
        }));
        assert_eq!(loaded.settings.terminal.font_size, 14);
        let found: Vec<_> = loaded
            .warnings
            .iter()
            .map(|w| (w.kind, w.key.clone().unwrap()))
            .collect();
        assert_eq!(
            found,
            [
                (WarningKind::UnknownSetting, "colors".to_owned()),
                (WarningKind::InvalidValue, "shell".to_owned()),
                (WarningKind::UnknownSetting, "terminal.ligatures".to_owned()),
            ]
        );
    }

    #[test]
    fn not_an_object_is_broken() {
        for text in ["{ not json", "[1, 2]", "\"text\"", ""] {
            assert_eq!(parse(text.as_bytes()), None, "{text:?}");
        }
    }

    #[test]
    fn version_newer_or_invalid_is_a_warning() {
        let newer = load(&json!({ "version": 7, "terminal": { "fontSize": 15 } }));
        assert_eq!(newer.settings.terminal.font_size, 15);
        assert_eq!(
            newer.warnings,
            [SettingsWarning::new(WarningKind::NewerVersion, VERSION_KEY)]
        );
        for bad in [json!(0), json!("1"), json!(-1)] {
            let loaded = load(&json!({ "version": bad }));
            assert_eq!(
                loaded.warnings,
                [SettingsWarning::new(WarningKind::InvalidValue, VERSION_KEY)]
            );
        }
    }

    #[test]
    fn migrations_run_from_the_file_version_on() {
        fn v1_to_v2(file: &mut Map<String, Value>) {
            file.insert("steps".into(), json!("1"));
        }
        fn v2_to_v3(file: &mut Map<String, Value>) {
            let steps = file.get("steps").and_then(Value::as_str).unwrap_or("");
            file.insert("steps".into(), json!(format!("{steps}2")));
        }
        let chain: &[Migration] = &[v1_to_v2, v2_to_v3];
        let run = |version| {
            let mut file = Map::new();
            migrate(&mut file, version, chain);
            file.get("steps").cloned()
        };
        assert_eq!(run(1), Some(json!("12")));
        assert_eq!(run(2), Some(json!("2")));
        assert_eq!(run(3), None);
        assert_eq!(run(9), None);
    }

    #[test]
    fn migration_list_matches_the_schema_version() {
        assert_eq!(MIGRATIONS.len() + 1, SETTINGS_SCHEMA_VERSION as usize);
    }

    #[test]
    fn with_value_checks_name_type_and_range() {
        let base = Settings::default();
        let bigger = with_value(&base, "terminal.fontSize", json!(20)).unwrap();
        assert_eq!(bigger.terminal.font_size, 20);
        assert_eq!(with_value(&base, "terminal.fontSize", json!(200)), None);
        assert_eq!(with_value(&base, "terminal.fontSize", json!("20")), None);
        assert_eq!(with_value(&base, "terminal.nope", json!(1)), None);
        assert_eq!(with_value(&base, "terminal", json!({})), None);
        assert_eq!(with_value(&base, "nope.fontSize", json!(1)), None);
    }
}
