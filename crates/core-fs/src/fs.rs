//! The `FileSystem` trait (local here, SFTP in core-ssh) and its local version.

use std::fmt::Debug;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use core_common::limits::VIEWER_MAX_IMAGE_BYTES;
use core_common::unix_ms;
use serde::Serialize;

use crate::content::{FileRead, FileVersion, ReadMode, image_mime, read_content, read_up_to};
use crate::entry::{DirListing, EntryKind, collect_listing, name_text};
use crate::error::FsError;
use crate::paths::{canonical_root, resolve_inside};
use crate::watch::{ChangeCallback, DirWatch, LocalWatch};

/// Facts about one file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FsStat {
    /// Folder, file or other (symlinks followed).
    pub kind: EntryKind,
    /// Size in bytes (0 for folders).
    pub size: u64,
    /// Last change, Unix time in ms (0 if unknown).
    pub modified_ms: u64,
}

/// File access the app needs. Paths are absolute and already validated
/// ([`FileSystem::resolve`]); the other methods don't check roots again,
/// except where noted.
///
/// Sync on purpose (decision #194): the Tauri layer runs calls on a blocking
/// thread, and the SFTP version waits for the server there.
pub trait FileSystem: Send + Sync + Debug {
    /// Canonical form of a folder the user opened (must exist and be a folder).
    ///
    /// # Errors
    /// [`FsError::NotFound`], [`FsError::NotAFolder`], [`FsError::InvalidPath`] (relative path)…
    fn open_root(&self, path: &Path) -> Result<PathBuf, FsError>;

    /// `rel` (`/`-separated, `""` = the root) as a canonical path that is
    /// inside `root` (canonical, from [`FileSystem::open_root`]), symlinks followed.
    ///
    /// # Errors
    /// [`FsError::InvalidPath`], [`FsError::OutsideRoot`], [`FsError::NotFound`]
    /// (a missing last part may also show up only at the next call).
    fn resolve(&self, root: &Path, rel: &str) -> Result<PathBuf, FsError>;

    /// Entries of `dir`, sorted (folders first, natural order), `.git` left out.
    /// `root` is the opened folder: symlinks that lead outside it are listed
    /// as [`EntryKind::Other`] so the UI never tries to follow them.
    ///
    /// # Errors
    /// [`FsError::NotFound`], [`FsError::NotAFolder`], [`FsError::PermissionDenied`]…
    fn list_dir(&self, root: &Path, dir: &Path) -> Result<DirListing, FsError>;

    /// Kind, size and change time of `path`.
    ///
    /// # Errors
    /// [`FsError::NotFound`], [`FsError::PermissionDenied`]…
    fn stat(&self, path: &Path) -> Result<FsStat, FsError>;

    /// Content of the file `path` for the viewer. With `known` equal to the
    /// file's current version nothing is read and `content` is `None`.
    ///
    /// # Errors
    /// [`FsError::NotAFile`] for anything but a regular file, [`FsError::NotFound`],
    /// [`FsError::PermissionDenied`]…
    fn read_file(
        &self,
        path: &Path,
        mode: ReadMode,
        known: Option<FileVersion>,
    ) -> Result<FileRead, FsError>;

    /// Bytes of an image file (at most `VIEWER_MAX_IMAGE_BYTES`).
    ///
    /// # Errors
    /// [`FsError::NotAnImage`] when it isn't an image or is too big, plus the
    /// errors of [`FileSystem::read_file`].
    fn read_image(&self, path: &Path) -> Result<Vec<u8>, FsError>;

    /// Starts a watch that reports changed folders to `on_change`. It watches
    /// nothing until [`DirWatch::set_dirs`] is called.
    ///
    /// # Errors
    /// [`FsError::Watch`] when the OS watcher can't start.
    fn watch(&self, on_change: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError>;
}

/// This computer's file system (std::fs + notify/inotify).
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFs;

impl FileSystem for LocalFs {
    fn open_root(&self, path: &Path) -> Result<PathBuf, FsError> {
        canonical_root(path)
    }

    fn resolve(&self, root: &Path, rel: &str) -> Result<PathBuf, FsError> {
        resolve_inside(root, rel)
    }

    fn list_dir(&self, root: &Path, dir: &Path) -> Result<DirListing, FsError> {
        list_entries(root, fs::read_dir(dir)?)
    }

    fn stat(&self, path: &Path) -> Result<FsStat, FsError> {
        let meta = fs::metadata(path)?;
        let modified_ms = meta.modified().map_or(0, unix_ms);
        Ok(FsStat {
            kind: kind_of(&meta.file_type()),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified_ms,
        })
    }

    fn read_file(
        &self,
        path: &Path,
        mode: ReadMode,
        known: Option<FileVersion>,
    ) -> Result<FileRead, FsError> {
        // The version is taken before reading: a write during the read makes the
        // file newer than it, so the next check reads again.
        let version = FileVersion::from(self.regular_file(path)?);
        let content = if known == Some(version) {
            None
        } else {
            let file = fs::File::open(path)?;
            Some(read_content(path, version.size, mode, file)?)
        };
        Ok(FileRead { version, content })
    }

    fn read_image(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        self.regular_file(path)?;
        let bytes = read_up_to(fs::File::open(path)?, VIEWER_MAX_IMAGE_BYTES + 1)?;
        if bytes.len() as u64 > VIEWER_MAX_IMAGE_BYTES || image_mime(path, &bytes).is_none() {
            return Err(FsError::NotAnImage);
        }
        Ok(bytes)
    }

    fn watch(&self, on_change: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError> {
        Ok(Box::new(LocalWatch::start(on_change)?))
    }
}

impl LocalFs {
    /// Stat of a regular file. Checked before opening: opening a named pipe
    /// would block until someone writes to it.
    fn regular_file(self, path: &Path) -> Result<FsStat, FsError> {
        let stat = self.stat(path)?;
        if stat.kind == EntryKind::File {
            Ok(stat)
        } else {
            Err(FsError::NotAFile)
        }
    }
}

/// The listing for what `read_dir` returns. `root`: see [`FileSystem::list_dir`].
fn list_entries(
    root: &Path,
    items: impl Iterator<Item = io::Result<fs::DirEntry>>,
) -> Result<DirListing, FsError> {
    // Reading itself failed (e.g. a network drive dropped): an error.
    let named = items.map(|item| {
        let item = item?;
        let (name, valid) = name_text(item.file_name().as_encoded_bytes());
        Ok((name, (item, valid)))
    });
    collect_listing(named, |(item, valid)| {
        // Its text is not its name: it can't be opened.
        if !valid {
            return Some((EntryKind::Other, false));
        }
        // `file_type` comes from readdir itself on Linux: no extra syscall.
        // An entry that vanished meanwhile is simply skipped.
        let file_type = item.file_type().ok()?;
        let symlink = file_type.is_symlink();
        let kind = if symlink {
            link_kind(root, &item.path())
        } else {
            kind_of(&file_type)
        };
        Some((kind, symlink))
    })
}

fn kind_of(file_type: &fs::FileType) -> EntryKind {
    if file_type.is_dir() {
        EntryKind::Dir
    } else if file_type.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

/// Kind of a symlink's target; `Other` when broken or outside `root`.
fn link_kind(root: &Path, link: &Path) -> EntryKind {
    let target: PathBuf = match link.canonicalize() {
        Ok(target) => target,
        Err(_) => return EntryKind::Other,
    };
    if !target.starts_with(root) {
        return EntryKind::Other;
    }
    match fs::metadata(&target) {
        Ok(meta) => kind_of(&meta.file_type()),
        Err(_) => EntryKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two names that differ only in bytes that aren't UTF-8: two rows, neither opens.
    #[test]
    fn names_that_are_not_utf8_are_unique_and_cannot_be_opened() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in [&b"caf\xE9"[..], b"caf\xE8"] {
            fs::write(root.join(OsStr::from_bytes(name)), "x").unwrap();
        }
        let listing = LocalFs.list_dir(&root, &root).unwrap();
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["caf\\xE8", "caf\\xE9"]);
        assert!(listing.entries.iter().all(|e| e.kind == EntryKind::Other));
    }

    #[test]
    fn a_folder_that_fails_while_being_read_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.txt"), "x").unwrap();
        // A network drive that drops after the first entries.
        let dropped = io::Error::from(io::ErrorKind::StaleNetworkFileHandle);
        let items = fs::read_dir(dir.path()).unwrap().chain([Err(dropped)]);
        assert!(matches!(
            list_entries(dir.path(), items),
            Err(FsError::Io(_))
        ));
    }
}
