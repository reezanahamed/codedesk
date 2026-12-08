//! Connects Claude usage: puts `statusline.sh` in front of the user's own status
//! line command, and takes it away again.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::SystemTime;

use core_common::limits::{
    CLAUDE_SETTINGS_CONNECT_TRIES, CLAUDE_SETTINGS_MAX_BYTES, USAGE_REMOVE_TRIES, USAGE_REMOVE_WAIT,
};
use core_common::{create_private_dir, write_atomic};
use serde::{Deserialize, Serialize};

use crate::claude_limits;
use crate::claude_settings as settings;
use crate::error::UsageError;
use crate::model::AgentUsage;

/// Agent id.
pub const CLAUDE: &str = "claude";

const SCRIPT: &str = include_str!("statusline.sh");
const SCRIPT_NAME: &str = "codedesk-statusline";
/// Before 1.0 (decision #262): `~/.local/share/aterminal/bin/aterminal-statusline`.
const OLD_SCRIPT_NAME: &str = "aterminal-statusline";
const BIN_DIR_NAME: &str = "bin";
/// Next to `bin`, where `statusline.sh` looks for it.
const USAGE_DIR_NAME: &str = "claude-usage";
const SETTINGS_NAME: &str = "settings.json";
const EMPTY_SETTINGS: &str = "{}";
const BACKUP_NAME: &str = "claude-statusline.json";

/// What [`ClaudeBridge::connect`] changed, so it can be undone exactly. Only the
/// status line is remembered: the rest of the settings can hold secrets.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Connection {
    /// The user's command as it was written in the file.
    original_command: Option<String>,
    /// There was no status line: the piece of text that was added.
    added: Option<String>,
    /// There was no settings file.
    created: bool,
}

/// The status line helper. Its place never changes (an AppImage's own path does).
#[derive(Debug)]
pub struct ClaudeBridge {
    settings: PathBuf,
    script: PathBuf,
    data: PathBuf,
    /// A copy of the connection note outside the data folder: the user's own status
    /// line command must survive a deleted data folder.
    backup: PathBuf,
}

impl ClaudeBridge {
    /// `claude_dir`: Claude's config folder (`~/.claude`). `data_dir`: the app's fixed
    /// data folder (`~/.local/share/codedesk`). `config_dir`: the app's config folder
    /// (for the copy of the connection note).
    #[must_use]
    pub fn new(claude_dir: &Path, data_dir: &Path, config_dir: &Path) -> Self {
        Self {
            settings: claude_dir.join(SETTINGS_NAME),
            script: data_dir.join(BIN_DIR_NAME).join(SCRIPT_NAME),
            data: data_dir.join(USAGE_DIR_NAME),
            backup: config_dir.join(BACKUP_NAME),
        }
    }

    /// Called once at app start: updates the helper to this app version, removes
    /// old limits.
    ///
    /// # Errors
    /// The helper couldn't be written.
    pub fn refresh(&self) -> Result<(), UsageError> {
        if self.is_connected() {
            self.install_script()?;
            // Not `sessions/`: that one needs the user's permission.
            create_private_dir(&self.limits_dir())?;
            self.restore_notes()?;
            for dir in [self.limits_dir(), self.sessions_dir()] {
                claude_limits::remove_old(&dir, SystemTime::now());
            }
        }
        Ok(())
    }

    /// Claude's status line is our helper.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.read_settings()
            .ok()
            .flatten()
            .and_then(|text| settings::find_command(&text).ok().flatten())
            .is_some_and(|found| found.command == self.command())
    }

    /// The limits Claude reported last.
    #[must_use]
    pub fn usage(&self) -> AgentUsage {
        let connected = self.is_connected();
        let (windows, updated_at_ms) = if connected {
            claude_limits::read_newest(&self.limits_dir())
        } else {
            (Vec::new(), None)
        };
        AgentUsage {
            agent: CLAUDE,
            connected,
            session_info: connected && self.sessions_dir().is_dir(),
            windows,
            updated_at_ms,
        }
    }

    /// Makes the helper Claude's status line command. It runs the user's own command.
    ///
    /// # Errors
    /// The settings can't be understood or written; they are then unchanged.
    pub fn connect(&self) -> Result<(), UsageError> {
        self.connect_within(CLAUDE_SETTINGS_CONNECT_TRIES)
    }

    /// [`Self::connect`]; starts again (at most `tries` times in all) when the
    /// settings file changed while the helper was being prepared.
    fn connect_within(&self, tries: u32) -> Result<(), UsageError> {
        let file = self.read_settings()?;
        let text = file.as_deref().unwrap_or(EMPTY_SETTINGS);
        let found = settings::find_command(text)?;
        if let Some(found) = &found {
            if found.command == self.command() {
                // Connected before v0.4.1 (the user has now agreed to more), or the
                // data folder was deleted.
                create_private_dir(&self.limits_dir())?;
                create_private_dir(&self.sessions_dir())?;
                self.restore_notes()?;
                return self.install_script();
            }
            if found.command.contains(SCRIPT_NAME) || found.command.contains(OLD_SCRIPT_NAME) {
                // The user built something around the helper. Running that from the
                // helper would never end.
                return Err(UsageError::UnsupportedStatusLine);
            }
        }
        let ours = serde_json::to_string(&self.command())?;
        let mut connection = Connection {
            created: file.is_none(),
            ..Connection::default()
        };
        let new_text = if let Some(found) = &found {
            connection.original_command = Some(found.raw.clone());
            settings::replace_command(text, found, &ours)
        } else {
            let (new_text, added) = settings::add_status_line(text, &ours)?;
            connection.added = Some(added);
            new_text
        };

        // The helper must be complete before Claude can run it.
        self.remove_data()?;
        create_private_dir(&self.limits_dir())?;
        create_private_dir(&self.sessions_dir())?;
        if let Some(found) = &found {
            write_atomic(&self.previous_file(), found.command.as_bytes())?;
        }
        let note = serde_json::to_vec_pretty(&connection)?;
        write_atomic(&self.connection_file(), &note)?;
        if let Some(dir) = self.backup.parent() {
            fs::create_dir_all(dir)?;
        }
        write_atomic(&self.backup, &note)?;
        self.install_script()?;
        if let Some(dir) = self.settings.parent() {
            fs::create_dir_all(dir)?;
        }
        // Claude or an editor saved the file meanwhile: start again from its new
        // text, so that change is kept (12.18).
        if self.read_settings()? != file {
            return match tries {
                0 | 1 => Err(UsageError::SettingsBusy),
                _ => self.connect_within(tries - 1),
            };
        }
        write_atomic(&self.settings, new_text.as_bytes())?;
        Ok(())
    }

    /// Puts the user's own status line back and removes the helper. A status line
    /// that isn't the helper (the user changed it) is left alone.
    ///
    /// # Errors
    /// The settings can't be understood or written; everything then stays connected.
    pub fn disconnect(&self) -> Result<(), UsageError> {
        if let Some(text) = self.read_settings()? {
            let found = settings::find_command(&text)?;
            if let Some(found) = found.filter(|found| found.command == self.command()) {
                let connection = self.read_connection();
                let restored = match &connection.original_command {
                    Some(raw) => settings::replace_command(&text, &found, raw),
                    None => settings::remove_status_line(&text, connection.added.as_deref())?,
                };
                if connection.created && settings::is_empty(&restored) {
                    fs::remove_file(&self.settings)?;
                } else {
                    write_atomic(&self.settings, restored.as_bytes())?;
                }
            }
        }
        // Claude's settings are done, so leftovers are no reason for an error. The
        // script goes first: then no new run of it can write into the data folder.
        for result in [
            remove_if_there(fs::remove_file(&self.script)),
            self.remove_data(),
            remove_if_there(fs::remove_file(&self.backup)),
        ] {
            if let Err(error) = result {
                tracing::warn!(%error, "couldn't remove a part of the Claude status line helper");
            }
        }
        Ok(())
    }

    /// A connection made before 1.0 (in `old_data_dir`, `~/.local/share/aterminal`)
    /// moves here (decision #262): its data folder (the user's own command, limits,
    /// the session info permission), then the script, then Claude's settings; the
    /// old script goes last. Nothing changes when it isn't connected there.
    /// `Ok(true)`: moved.
    ///
    /// # Errors
    /// A step failed; the steps before it are kept, and the old helper still works
    /// until Claude's settings point here.
    pub fn move_from_old(&self, old_data_dir: &Path) -> Result<bool, UsageError> {
        let old_script = old_data_dir.join(BIN_DIR_NAME).join(OLD_SCRIPT_NAME);
        let Some(text) = self.read_settings()? else {
            return Ok(false);
        };
        let found = settings::find_command(&text)?;
        let Some(found) = found.filter(|found| found.command == shell_command(&old_script)) else {
            return Ok(false);
        };
        let old_data = old_data_dir.join(USAGE_DIR_NAME);
        if old_data.is_dir() && !self.data.exists() {
            if let Some(dir) = self.data.parent() {
                create_private_dir(dir)?;
            }
            fs::rename(&old_data, &self.data)?;
        }
        self.restore_notes()?;
        self.install_script()?;
        let ours = serde_json::to_string(&self.command())?;
        write_atomic(
            &self.settings,
            settings::replace_command(&text, &found, &ours).as_bytes(),
        )?;
        // Empty folders only; a leftover is no reason for an error.
        let leftovers = [
            remove_if_there(fs::remove_file(&old_script)),
            remove_if_there(fs::remove_dir(old_data_dir.join(BIN_DIR_NAME))),
            remove_if_there(fs::remove_dir(old_data_dir)),
        ];
        for error in leftovers.into_iter().filter_map(Result::err) {
            tracing::debug!(%error, "old status line helper not fully removed");
        }
        Ok(true)
    }

    /// The command for Claude's settings (run by `/bin/sh -c`).
    fn command(&self) -> String {
        shell_command(&self.script)
    }

    fn limits_dir(&self) -> PathBuf {
        self.data.join("limits")
    }

    /// Where the helper saves model, effort and context size per terminal. The
    /// helper only does so while the folder exists: it is the user's permission.
    #[must_use]
    pub fn sessions_dir(&self) -> PathBuf {
        self.data.join("sessions")
    }

    /// Read by `statusline.sh`.
    fn previous_file(&self) -> PathBuf {
        self.data.join("previous-command")
    }

    fn connection_file(&self) -> PathBuf {
        self.data.join("connection.json")
    }

    /// The note, or its copy when the data folder is gone.
    fn read_note(&self) -> Option<Connection> {
        [self.connection_file(), self.backup.clone()]
            .iter()
            .find_map(|file| serde_json::from_slice(&fs::read(file).ok()?).ok())
    }

    /// Connected, but the data folder was deleted: the note and the user's own command
    /// (which `statusline.sh` runs) come back from the copy.
    fn restore_notes(&self) -> Result<(), UsageError> {
        let Some(connection) = self.read_note() else {
            return Ok(());
        };
        if !self.connection_file().exists() {
            write_atomic(
                &self.connection_file(),
                &serde_json::to_vec_pretty(&connection)?,
            )?;
        }
        let previous = connection
            .original_command
            .and_then(|raw| serde_json::from_str::<String>(&raw).ok());
        if let Some(command) = previous
            && !self.previous_file().exists()
        {
            write_atomic(&self.previous_file(), command.as_bytes())?;
        }
        Ok(())
    }

    /// Without a readable note, the helper is simply removed from the settings —
    /// unless the previous command is still known.
    fn read_connection(&self) -> Connection {
        self.read_note().unwrap_or_else(|| Connection {
            original_command: fs::read_to_string(self.previous_file())
                .ok()
                .and_then(|command| serde_json::to_string(&command).ok()),
            ..Connection::default()
        })
    }

    fn read_settings(&self) -> Result<Option<String>, UsageError> {
        let file = match fs::File::open(&self.settings) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut bytes = Vec::new();
        file.take(CLAUDE_SETTINGS_MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > CLAUDE_SETTINGS_MAX_BYTES {
            return Err(UsageError::BrokenSettings);
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| UsageError::BrokenSettings)
    }

    fn install_script(&self) -> Result<(), UsageError> {
        if let Some(dir) = self.script.parent() {
            create_private_dir(dir)?;
        }
        if fs::read(&self.script).ok().as_deref() != Some(SCRIPT.as_bytes()) {
            write_atomic(&self.script, SCRIPT.as_bytes())?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.script, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }

    /// Tries a few times: a helper that still runs can write a file meanwhile.
    fn remove_data(&self) -> io::Result<()> {
        let remove = || remove_if_there(fs::remove_dir_all(&self.data));
        for _ in 1..USAGE_REMOVE_TRIES {
            if remove().is_ok() {
                return Ok(());
            }
            thread::sleep(USAGE_REMOVE_WAIT);
        }
        remove()
    }
}

/// `path` as a `/bin/sh -c` command: quoted unless it is plain.
fn shell_command(path: &Path) -> String {
    let path = path.to_string_lossy();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@".contains(c);
    if path.chars().all(plain) {
        path.into_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

fn remove_if_there(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
