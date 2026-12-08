//! The app was called "aterminal" until v0.9 (decision #251). Its folders are
//! named after the app id, so the new id finds nothing: on the first start of
//! CodeDesk the old folders are moved to the new names (settings, tabs, hosts,
//! known hosts, window size, logs). Runs before Tauri starts: Tauri opens the
//! window, and reads its saved size, before the app's own setup runs.

use std::io;
use std::path::{Path, PathBuf};

/// The app id until v0.9 (`identifier` in `tauri.conf.json`).
pub const OLD_APP_ID: &str = "dev.aterminal.desktop";

/// What happened to one folder, logged once logging runs.
#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    /// The old folder now has the new name.
    Done { from: PathBuf, to: PathBuf },
    /// Both exist: the new one is kept, the old one stays for the user.
    BothExist { old: PathBuf },
    /// Couldn't be moved; the app starts fresh in the new folder.
    Failed { from: PathBuf, error: String },
}

/// Moves `<base>/<old_id>` to `<base>/<new_id>` in every base folder where only
/// the old one exists. Both on the same disk (same base): a rename, no copy.
pub fn move_folders(bases: &[PathBuf], old_id: &str, new_id: &str) -> Vec<Moved> {
    let mut moved = Vec::new();
    for base in bases {
        let (from, to) = (base.join(old_id), base.join(new_id));
        if !from.is_dir() {
            continue;
        }
        if to.exists() {
            moved.push(Moved::BothExist { old: from });
            continue;
        }
        moved.push(match std::fs::rename(&from, &to) {
            Ok(()) => Moved::Done { from, to },
            Err(error) => Moved::Failed {
                from,
                error: error.to_string(),
            },
        });
    }
    moved
}

/// The folders Tauri names after the app id on Linux: config, data (also the
/// logs and the web view's storage) and cache (XDG base directories).
#[cfg(target_os = "linux")]
pub fn base_folders() -> io::Result<Vec<PathBuf>> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
    let xdg = |var: &str, default: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(default))
    };
    Ok(vec![
        xdg("XDG_CONFIG_HOME", ".config"),
        xdg("XDG_DATA_HOME", ".local/share"),
        xdg("XDG_CACHE_HOME", ".cache"),
    ])
}

/// v2 platforms never had the old name.
#[cfg(not(target_os = "linux"))]
pub fn base_folders() -> io::Result<Vec<PathBuf>> {
    Ok(Vec::new())
}

/// Logs what [`move_folders`] did.
pub fn log(moved: &[Moved]) {
    for entry in moved {
        match entry {
            Moved::Done { from, to } => {
                tracing::info!(from = %show(from), to = %show(to), "moved a folder of the old app name")
            }
            Moved::BothExist { old } => {
                tracing::warn!(old = %show(old), "a folder of the old app name is left: the new one exists")
            }
            Moved::Failed { from, error } => {
                tracing::warn!(from = %show(from), %error, "couldn't move a folder of the old app name")
            }
        }
    }
}

fn show(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "dev.codedesk.desktop";

    #[test]
    fn the_old_folders_get_the_new_name_with_their_files() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(OLD_APP_ID);
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        let moved = move_folders(&[base.path().to_path_buf()], OLD_APP_ID, NEW);
        assert!(matches!(moved.as_slice(), [Moved::Done { .. }]));
        assert_eq!(
            std::fs::read_to_string(base.path().join(NEW).join("settings.json")).unwrap(),
            "{}"
        );
        assert!(!old.exists());
        // The next start finds nothing to do.
        assert!(move_folders(&[base.path().to_path_buf()], OLD_APP_ID, NEW).is_empty());
    }

    #[test]
    fn a_new_folder_is_never_written_over() {
        let base = tempfile::tempdir().unwrap();
        for id in [OLD_APP_ID, NEW] {
            std::fs::create_dir(base.path().join(id)).unwrap();
            std::fs::write(base.path().join(id).join("state.json"), id).unwrap();
        }
        let moved = move_folders(&[base.path().to_path_buf()], OLD_APP_ID, NEW);
        assert!(matches!(moved.as_slice(), [Moved::BothExist { .. }]));
        assert_eq!(
            std::fs::read_to_string(base.path().join(NEW).join("state.json")).unwrap(),
            NEW
        );
        assert!(base.path().join(OLD_APP_ID).exists());
    }

    #[test]
    fn nothing_happens_without_old_folders() {
        let base = tempfile::tempdir().unwrap();
        assert!(move_folders(&[base.path().join("missing")], OLD_APP_ID, NEW).is_empty());
    }
}
