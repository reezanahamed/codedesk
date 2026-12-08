//! Safe file writing.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Added to the file name while the new content is being written.
const TEMP_SUFFIX: &str = ".aterm-tmp";

/// A folder only its owner can open.
#[cfg(unix)]
const PRIVATE_DIR_MODE: u32 = 0o700;

/// Most links followed to find a missing file's place (Linux's own limit).
const SYMLINKS_MAX: usize = 40;

/// Makes each temp name of this process its own.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Creates `dir` and its missing parents; new folders can only be opened by the
/// user. An existing folder keeps its permissions.
///
/// # Errors
/// A folder can't be created.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(PRIVATE_DIR_MODE);
    }
    builder.create(dir)
}

/// Like [`create_private_dir`], and an existing `dir` is made private too: for
/// the app's own folders (config, logs), whatever older versions left (12.18).
///
/// # Errors
/// The folder can't be created or its permissions can't be set.
pub fn make_private_dir(dir: &Path) -> io::Result<()> {
    create_private_dir(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR_MODE))?;
    }
    Ok(())
}

/// Replaces `path` with `bytes` in one step: a crash or a reader never sees a
/// half-written file. Keeps the permissions of an existing file; a new file can
/// only be read by the user. A symlink stays a symlink (its target is replaced).
///
/// # Errors
/// The folder doesn't exist, or writing failed (the old file is then untouched).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = real_target(path)?;
    // Each write has its own temp file: two writers (two copies of the app) never
    // write into the same one.
    let mut temp = target.clone().into_os_string();
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    temp.push(format!(".{}.{write}{TEMP_SUFFIX}", std::process::id()));
    let temp = Path::new(&temp);
    let written = write_new(temp, bytes)
        .and_then(|()| match fs::metadata(&target) {
            Ok(old) => fs::set_permissions(temp, old.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(temp, &target));
    if written.is_err() {
        let _ = fs::remove_file(temp);
    }
    written
}

/// The file that a write of `path` replaces: the end of its links. A link to a
/// file that doesn't exist yet stays a link (its target is created).
fn real_target(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..SYMLINKS_MAX {
        match fs::canonicalize(&path) {
            Ok(target) => return Ok(target),
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Err(_) => {}
        }
        let is_link = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink());
        if !is_link {
            return Ok(path);
        }
        let points_to = fs::read_link(&path)?;
        path = match path.parent() {
            Some(parent) => parent.join(points_to),
            None => points_to,
        };
    }
    Err(io::Error::other("too many symbolic links"))
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Left over from a crash; also makes sure the mode below is used.
    let _ = fs::remove_file(path);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn makes_new_and_old_app_folders_private() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("old");
        fs::create_dir(&old).unwrap();
        fs::set_permissions(&old, fs::Permissions::from_mode(0o775)).unwrap();
        let new = root.path().join("a").join("b");
        make_private_dir(&old).unwrap();
        make_private_dir(&new).unwrap();
        assert_eq!(mode(&old), PRIVATE_DIR_MODE);
        assert_eq!(mode(&new), PRIVATE_DIR_MODE);
    }

    #[test]
    fn new_files_are_private_and_existing_permissions_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        write_atomic(&path, b"1").unwrap();
        assert_eq!(mode(&path), 0o600);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write_atomic(&path, b"2").unwrap();
        assert_eq!(mode(&path), 0o644);
        assert_eq!(fs::read(&path).unwrap(), b"2");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_symlink_stays_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.json");
        let link = dir.path().join("link.json");
        fs::write(&real, b"old").unwrap();
        symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&real).unwrap(), b"new");
    }

    #[test]
    fn a_link_to_a_file_not_there_yet_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("dotfiles")).unwrap();
        let link = dir.path().join("settings.json");
        symlink("dotfiles/settings.json", &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(
            fs::read(dir.path().join("dotfiles/settings.json")).unwrap(),
            b"new"
        );
    }

    /// Two copies of the app saving the same file at once.
    #[test]
    fn writers_at_the_same_time_never_leave_a_cut_file() {
        const WRITERS: u8 = 8;
        const SIZE: usize = 256 * 1024;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::thread::scope(|scope| {
            for writer in 0..WRITERS {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(path, &vec![b'a' + writer; SIZE]).unwrap();
                    }
                });
            }
        });
        let content = fs::read(&path).unwrap();
        assert_eq!(content.len(), SIZE);
        assert!(content.iter().all(|byte| *byte == content[0]));
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp files"
        );
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(write_atomic(&dir.path().join("no/a.json"), b"1").is_err());
    }
}
