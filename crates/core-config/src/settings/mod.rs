//! `settings.json`: the user's settings (Settings page, or edited by hand).
//!
//! Unlike `state.json` the file is meant to be read and edited by people, so
//! it has fixed, typed sections and camelCase names. Loading is forgiving: a
//! bad value only resets that one setting (with a warning), see [`load`].

mod choices;
mod load;
mod store;

pub use choices::{
    SettingsChoices, ShellChoice, installed_shells, monospace_fonts, settings_choices,
};

pub use load::{SettingsWarning, WarningKind};
pub use store::{SettingsSnapshot, SettingsStore};

use serde::{Deserialize, Serialize};

/// File name of the settings file inside the app config folder.
pub const SETTINGS_FILE_NAME: &str = "settings.json";
/// A broken settings file is moved here before the app writes a new one, so
/// the user's text is never lost.
pub const CORRUPT_SETTINGS_FILE_NAME: &str = "settings.json.corrupt";
/// A file with wrong or unknown settings is copied here before the app writes
/// over it, so what the user typed is never lost.
pub const BACKUP_SETTINGS_FILE_NAME: &str = "settings.json.backup";
/// Current schema version. Raise it together with a new entry in
/// `load::MIGRATIONS` when a setting is renamed or changes its meaning.
pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

/// Terminal font size in px (the design's stepper range).
pub const FONT_SIZE_MIN: u32 = 10;
/// See [`FONT_SIZE_MIN`].
pub const FONT_SIZE_MAX: u32 = 24;
/// Default terminal font size (the design token `--terminal-font-size`).
pub const FONT_SIZE_DEFAULT: u32 = 13;
/// Fewest lines a tab keeps for scrolling back.
pub const SCROLLBACK_MIN: u32 = 100;
/// Most lines a tab keeps. More costs a lot of memory with many tabs.
pub const SCROLLBACK_MAX: u32 = 100_000;
/// Default history length (the value used before settings existed).
pub const SCROLLBACK_DEFAULT: u32 = 10_000;
/// Longest font name accepted.
pub const FONT_FAMILY_MAX_LEN: usize = 64;
/// The font bundled with the app.
pub const FONT_FAMILY_DEFAULT: &str = "JetBrains Mono";
/// Longest shell path accepted.
pub const SHELL_PATH_MAX_LEN: usize = 4096;

/// All settings. Every field always has a value (defaults fill the gaps).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Terminal look.
    pub terminal: TerminalSettings,
    /// Which shell new tabs start.
    pub shell: ShellSettings,
    /// How the app tells you an agent needs you.
    pub notifications: NotificationSettings,
    /// Agents and the usage panel.
    pub agents: AgentSettings,
    /// Servers.
    pub ssh: SshSettings,
    /// Colors.
    pub look: LookSettings,
}

/// Settings → Terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSettings {
    /// px, [`FONT_SIZE_MIN`]..=[`FONT_SIZE_MAX`]. Also used by the file list and viewer.
    pub font_size: u32,
    /// A monospace font installed on this computer (or the bundled one).
    pub font_family: String,
    /// How the cursor looks.
    pub cursor_style: CursorStyle,
    /// Lines each tab keeps, [`SCROLLBACK_MIN`]..=[`SCROLLBACK_MAX`].
    pub scrollback: u32,
    /// Draw with the GPU (WebGL) when it works; off = always the DOM renderer.
    pub gpu: bool,
    /// Warn before pasting many lines at a plain shell prompt.
    pub paste_warning: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            font_size: FONT_SIZE_DEFAULT,
            font_family: FONT_FAMILY_DEFAULT.to_owned(),
            cursor_style: CursorStyle::default(),
            scrollback: SCROLLBACK_DEFAULT,
            gpu: true,
            paste_warning: true,
        }
    }
}

/// Terminal cursor shape (xterm's `cursorStyle`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    /// A full cell.
    #[default]
    Block,
    /// A thin line before the character.
    Bar,
    /// A line under the character.
    Underline,
}

/// Settings → Shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    /// Absolute path of the shell for new local tabs; empty = the login shell.
    pub default_shell: String,
    /// Plain "+" opens the folder of the tab you are in.
    pub new_tab_same_folder: bool,
}

impl Default for ShellSettings {
    fn default() -> Self {
        Self {
            default_shell: String::new(),
            new_tab_same_folder: true,
        }
    }
}

/// Settings → Notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    /// Popup inside the app (bottom right).
    pub popup: bool,
    /// System notification while the app is in the background.
    pub system: bool,
    /// A short sound with the notification.
    pub sound: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            popup: true,
            system: true,
            sound: false,
        }
    }
}

/// Settings → Agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSettings {
    /// Show the usage panel (bottom of the sidebar).
    pub usage_panel: bool,
    /// Read Codex's own usage files.
    pub codex_usage: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            usage_panel: true,
            codex_usage: true,
        }
    }
}

/// Settings → SSH.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshSettings {
    /// Install the helper on servers that don't have it.
    pub helper_policy: HelperPolicy,
}

/// Whether the helper may be installed on servers that don't have it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HelperPolicy {
    /// Ask on every server where it isn't installed.
    #[default]
    Ask,
    /// Install without a question.
    Always,
    /// Don't use it.
    Never,
}

/// Settings → Look.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookSettings {
    /// Accent color.
    pub accent: Accent,
}

/// The accent colors of the design (the hex values live in the frontend theme).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// The default.
    #[default]
    Orange,
    /// Yellow-orange.
    Amber,
    /// Blue.
    Blue,
    /// Green.
    Green,
}

impl Settings {
    /// Checks the limits the types alone don't cover. `Err` names the first
    /// setting that is out of range, as `section.key`.
    pub fn check(&self) -> Result<(), &'static str> {
        let terminal = &self.terminal;
        if !(FONT_SIZE_MIN..=FONT_SIZE_MAX).contains(&terminal.font_size) {
            return Err("terminal.fontSize");
        }
        if !valid_font_family(&terminal.font_family) {
            return Err("terminal.fontFamily");
        }
        if !(SCROLLBACK_MIN..=SCROLLBACK_MAX).contains(&terminal.scrollback) {
            return Err("terminal.scrollback");
        }
        if !valid_shell(&self.shell.default_shell) {
            return Err("shell.defaultShell");
        }
        Ok(())
    }
}

/// The name ends up in CSS (`font-family`) and the terminal: only plain
/// characters, so it can't break out of the quotes.
fn valid_font_family(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() == name.len()
        && name.len() <= FONT_FAMILY_MAX_LEN
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

/// Empty (= login shell) or an absolute path without control characters.
/// Whether it exists is checked when a tab starts: it may be installed later.
fn valid_shell(path: &str) -> bool {
    path.is_empty()
        || (path.starts_with('/')
            && path.len() <= SHELL_PATH_MAX_LEN
            && !path.chars().any(char::is_control))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_are_valid_and_match_the_design() {
        let settings = Settings::default();
        assert_eq!(settings.check(), Ok(()));
        assert_eq!(
            serde_json::to_value(&settings).unwrap(),
            json!({
                "terminal": {
                    "fontSize": 13, "fontFamily": "JetBrains Mono", "cursorStyle": "block",
                    "scrollback": 10000, "gpu": true, "pasteWarning": true
                },
                "shell": { "defaultShell": "", "newTabSameFolder": true },
                "notifications": { "popup": true, "system": true, "sound": false },
                "agents": { "usagePanel": true, "codexUsage": true },
                "ssh": { "helperPolicy": "ask" },
                "look": { "accent": "orange" }
            })
        );
    }

    #[test]
    fn check_finds_values_out_of_range() {
        let mut settings = Settings::default();
        settings.terminal.font_size = FONT_SIZE_MAX + 1;
        assert_eq!(settings.check(), Err("terminal.fontSize"));

        let mut settings = Settings::default();
        settings.terminal.scrollback = SCROLLBACK_MIN - 1;
        assert_eq!(settings.check(), Err("terminal.scrollback"));

        for bad in [
            "",
            " Mono",
            "Mono'; x",
            "a\"b",
            &"m".repeat(FONT_FAMILY_MAX_LEN + 1),
        ] {
            let mut settings = Settings::default();
            settings.terminal.font_family = bad.to_owned();
            assert_eq!(settings.check(), Err("terminal.fontFamily"), "{bad:?}");
        }
        let mut settings = Settings::default();
        settings.terminal.font_family = "Fira Code 2.1_x-y".to_owned();
        assert_eq!(settings.check(), Ok(()));

        for bad in ["bash", "/bin/ba\nsh"] {
            let mut settings = Settings::default();
            settings.shell.default_shell = bad.to_owned();
            assert_eq!(settings.check(), Err("shell.defaultShell"), "{bad:?}");
        }
        let mut settings = Settings::default();
        settings.shell.default_shell = "/usr/bin/fish".to_owned();
        assert_eq!(settings.check(), Ok(()));
    }
}
