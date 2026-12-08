//! Files on a server (Phase 10): the [`FileSystem`] of core-fs over SFTP.
//!
//! Kinds, limits, sorting and hidden names come from core-fs, so a server
//! folder looks exactly like a local one. Paths are checked on the server.

use std::ffi::OsString;
use std::fmt;
use std::future::Future;
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_common::limits::{SSH_SFTP_REQUEST_TIMEOUT, VIEWER_MAX_IMAGE_BYTES};
use core_fs::{
    ChangeCallback, DirListing, DirWatch, EntryKind, FileRead, FileSystem, FileVersion, FsError,
    FsStat, PollTiming, PollWatch, ReadMode, collect_listing, image_mime, join_relative,
    read_content, read_up_to,
};
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::{RawSftpSession, SftpSession};
use russh_sftp::protocol::{FileAttributes, FileType, SftpString, StatusCode};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::runtime::Handle;

use crate::connection::Connection;
use crate::error::SshError;
use crate::sftp::{open_raw_sftp, open_sftp};
use crate::sftp_list;
use crate::sftp_poll::SftpScanner;

/// The files of one server, through two SFTP channels (their requests run side
/// by side): one for files, one for folder listings that ask many parts at once.
///
/// Every method waits for the server with `block_on`: call them on a blocking
/// thread (`spawn_blocking`), never on a runtime thread (decision #194).
pub struct SftpFs {
    sftp: Arc<SftpSession>,
    lister: Arc<RawSftpSession>,
    runtime: Handle,
}

impl fmt::Debug for SftpFs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SftpFs").finish_non_exhaustive()
    }
}

impl SftpFs {
    /// Opens the SFTP channels on `connection`. `runtime`: where the connection runs.
    ///
    /// # Errors
    /// The server refuses SFTP, or the connection is gone.
    pub async fn open(connection: &Connection, runtime: Handle) -> Result<Self, SshError> {
        let (sftp, lister) = tokio::try_join!(
            open_sftp(connection, SSH_SFTP_REQUEST_TIMEOUT),
            open_raw_sftp(connection, SSH_SFTP_REQUEST_TIMEOUT),
        )?;
        Ok(Self {
            sftp: Arc::new(sftp),
            lister: Arc::new(lister),
            runtime,
        })
    }

    /// The user's home folder on the server (where SFTP starts).
    ///
    /// # Errors
    /// The server doesn't answer.
    pub fn home(&self) -> Result<PathBuf, FsError> {
        self.canonical(Path::new("."))
    }

    /// Lists folders for a polling watch, on this channel.
    pub(crate) fn scanner(&self) -> SftpScanner {
        SftpScanner::new(Arc::clone(&self.lister), self.runtime.clone())
    }

    fn wait<T>(&self, work: impl Future<Output = Result<T, SftpError>>) -> Result<T, FsError> {
        self.runtime.block_on(work).map_err(fs_error)
    }

    /// `realpath` on the server: absolute, `..` and symlinks resolved.
    fn canonical(&self, path: &Path) -> Result<PathBuf, FsError> {
        let found = self.wait(self.sftp.canonicalize(sftp_path(path)))?;
        Ok(local_path(found))
    }

    fn attrs(&self, path: &Path) -> Result<FileAttributes, FsError> {
        self.wait(self.sftp.metadata(sftp_path(path)))
    }

    /// Kind of a symlink's target; `Other` when broken or outside `root`.
    fn link_kind(&self, root: &Path, link: &Path) -> EntryKind {
        match self.canonical(link) {
            Ok(target) if target.starts_with(root) => self
                .attrs(&target)
                .map_or(EntryKind::Other, |attrs| kind_of(attrs.file_type())),
            _ => EntryKind::Other,
        }
    }

    /// Stat of a regular file. Checked before opening: opening a named pipe
    /// would block the server's SFTP program until someone writes to it.
    fn regular_file(&self, path: &Path) -> Result<FsStat, FsError> {
        let stat = self.stat(path)?;
        if stat.kind == EntryKind::File {
            Ok(stat)
        } else {
            Err(FsError::NotAFile)
        }
    }

    /// Reads with `read`, then closes the file (errors at closing don't matter
    /// for reading).
    fn with_file<T>(
        &self,
        path: &Path,
        read: impl FnOnce(&mut BlockingReader<'_, russh_sftp::client::fs::File>) -> Result<T, FsError>,
    ) -> Result<T, FsError> {
        let file = self.wait(self.sftp.open(sftp_path(path)))?;
        let mut reader = BlockingReader {
            runtime: &self.runtime,
            inner: file,
        };
        let result = read(&mut reader);
        let _ = self.runtime.block_on(reader.inner.close());
        result
    }
}

impl FileSystem for SftpFs {
    fn open_root(&self, path: &Path) -> Result<PathBuf, FsError> {
        if !path.is_absolute() {
            return Err(FsError::InvalidPath);
        }
        let canonical = self.canonical(path)?;
        match self.stat(&canonical)?.kind {
            EntryKind::Dir => Ok(canonical),
            _ => Err(FsError::NotAFolder),
        }
    }

    fn resolve(&self, root: &Path, rel: &str) -> Result<PathBuf, FsError> {
        let joined = join_relative(root, rel)?;
        if joined == root {
            // Already canonical: saves a trip to the server.
            return Ok(joined);
        }
        let canonical = self.canonical(&joined)?;
        if canonical.starts_with(root) {
            Ok(canonical)
        } else {
            Err(FsError::OutsideRoot)
        }
    }

    fn list_dir(&self, root: &Path, dir: &Path) -> Result<DirListing, FsError> {
        let entries = match self.wait(sftp_list::list_dir(&self.lister, sftp_path(dir))) {
            Ok(entries) => entries,
            // SFTP has no "not a folder" answer (OpenSSH says "no such file");
            // say it like the local one does.
            Err(FsError::NotFound | FsError::Io(_))
                if self.stat(dir).is_ok_and(|stat| stat.kind != EntryKind::Dir) =>
            {
                return Err(FsError::NotAFolder);
            }
            Err(error) => return Err(error),
        };
        let named = entries
            .into_iter()
            .map(|listed| Ok((listed.name.clone(), listed)));
        collect_listing(named, |listed| {
            // Its text is not its name: it can't be opened.
            if !listed.valid {
                return Some((EntryKind::Other, false));
            }
            // The server lists with lstat: a symlink says so itself.
            let file_type = listed.attrs.file_type();
            let symlink = file_type.is_symlink();
            let kind = if symlink {
                self.link_kind(root, &dir.join(&listed.name))
            } else {
                kind_of(file_type)
            };
            Some((kind, symlink))
        })
    }

    fn stat(&self, path: &Path) -> Result<FsStat, FsError> {
        let attrs = self.attrs(path)?;
        let kind = kind_of(attrs.file_type());
        Ok(FsStat {
            kind,
            size: if kind == EntryKind::Dir {
                0
            } else {
                attrs.len()
            },
            modified_ms: modified_ms(&attrs),
        })
    }

    fn read_file(
        &self,
        path: &Path,
        mode: ReadMode,
        known: Option<FileVersion>,
    ) -> Result<FileRead, FsError> {
        // Taken before reading, as in `LocalFs`: a write meanwhile makes it newer.
        let version = FileVersion::from(self.regular_file(path)?);
        let content = if known == Some(version) {
            None
        } else {
            Some(self.with_file(path, |file| read_content(path, version.size, mode, file))?)
        };
        Ok(FileRead { version, content })
    }

    fn read_image(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        self.regular_file(path)?;
        let bytes = self.with_file(path, |file| read_up_to(file, VIEWER_MAX_IMAGE_BYTES + 1))?;
        if bytes.len() as u64 > VIEWER_MAX_IMAGE_BYTES || image_mime(path, &bytes).is_none() {
            return Err(FsError::NotAnImage);
        }
        Ok(bytes)
    }

    fn watch(&self, on_change: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError> {
        // No change events over SFTP: list again and compare (decision #195).
        let watch = PollWatch::start(Box::new(self.scanner()), PollTiming::default(), on_change)?;
        Ok(Box::new(watch))
    }
}

/// A sync `Read` over an SFTP file, so core-fs's readers can be shared.
/// The file asks for several parts at once, so small reads are cheap.
pub(crate) struct BlockingReader<'a, R> {
    runtime: &'a Handle,
    inner: R,
}

impl<R: AsyncRead + Unpin> Read for BlockingReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.runtime.block_on(self.inner.read(buf))
    }
}

/// Last change in ms; SFTP v3 has whole seconds only.
pub(crate) fn modified_ms(attrs: &FileAttributes) -> u64 {
    attrs.mtime.map_or(0, |seconds| u64::from(seconds) * 1000)
}

pub(crate) fn kind_of(file_type: FileType) -> EntryKind {
    match file_type {
        FileType::Dir => EntryKind::Dir,
        FileType::File => EntryKind::File,
        FileType::Symlink | FileType::Other => EntryKind::Other,
    }
}

/// Server paths are bytes; they may not be UTF-8 (Unix clients only, v1).
pub(crate) fn sftp_path(path: &Path) -> SftpString {
    SftpString::from(path.as_os_str().as_bytes())
}

fn local_path(path: SftpString) -> PathBuf {
    PathBuf::from(OsString::from_vec(path.into_bytes()))
}

/// SFTP errors as core-fs errors. Server messages carry no paths.
pub(crate) fn fs_error(error: SftpError) -> FsError {
    match error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => FsError::NotFound,
            StatusCode::PermissionDenied => FsError::PermissionDenied,
            code => FsError::Io(io::Error::other(format!(
                "{code}: {}",
                status.error_message
            ))),
        },
        SftpError::Timeout => FsError::Io(io::Error::new(
            io::ErrorKind::TimedOut,
            "the server doesn't answer",
        )),
        other => FsError::Io(io::Error::other(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use russh_sftp::protocol::Status;

    use super::*;

    fn status(status_code: StatusCode) -> SftpError {
        SftpError::Status(Status {
            id: 1,
            status_code,
            error_message: "msg".into(),
            language_tag: String::new(),
        })
    }

    #[test]
    fn server_errors_map_to_fs_errors() {
        assert!(matches!(
            fs_error(status(StatusCode::NoSuchFile)),
            FsError::NotFound
        ));
        assert!(matches!(
            fs_error(status(StatusCode::PermissionDenied)),
            FsError::PermissionDenied
        ));
        assert!(matches!(
            fs_error(status(StatusCode::Failure)),
            FsError::Io(_)
        ));
        let FsError::Io(timeout) = fs_error(SftpError::Timeout) else {
            panic!("not an I/O error");
        };
        assert_eq!(timeout.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn paths_keep_their_bytes() {
        let odd = PathBuf::from(OsString::from_vec(b"/srv/caf\xe9".to_vec()));
        assert_eq!(local_path(sftp_path(&odd)), odd);
    }
}
