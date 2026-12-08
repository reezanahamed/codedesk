//! Files and git of a server for the app (Phase 10.4): always through the
//! connection of now, so a folder keeps working after a reconnect.

use std::fmt;
use std::path::{Path, PathBuf};

use core_common::ConnectionId;
use core_fs::{
    ChangeCallback, DirListing, DirScanner, DirSnapshot, DirWatch, EntryKind, FileRead, FileSystem,
    FileVersion, FsError, FsStat, PollTiming, PollWatch, ReadMode,
};
use core_git::{GitError, GitStatus, GitStatusProvider, RepoInfo};
use tokio::runtime::Handle;

use crate::manager::ConnectionManager;
use crate::remote_git::RemoteGit;
use crate::sftp_fs::SftpFs;

/// [`FileSystem`] and [`GitStatusProvider`] of one connection's server. While
/// the connection is down every call is [`FsError::Offline`] (git: an error);
/// after a reconnect it works again on a new SFTP channel. Blocking, like [`SftpFs`].
#[derive(Clone)]
pub struct ServerFiles {
    manager: ConnectionManager,
    id: ConnectionId,
    runtime: Handle,
}

impl fmt::Debug for ServerFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerFiles")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl ServerFiles {
    pub(crate) fn new(manager: ConnectionManager, id: ConnectionId, runtime: Handle) -> Self {
        Self {
            manager,
            id,
            runtime,
        }
    }

    /// Runs `work` on the SFTP channel of now. An I/O error may mean the channel
    /// itself broke: the next call opens a new one.
    fn with<T>(&self, work: impl FnOnce(&SftpFs) -> Result<T, FsError>) -> Result<T, FsError> {
        let (_, sftp) = self.manager.sftp(self.id, &self.runtime)?;
        let result = work(&sftp);
        if matches!(result, Err(FsError::Io(_))) {
            self.manager.forget_sftp(self.id, &sftp);
        }
        result
    }

    /// The user's home folder on the server.
    ///
    /// # Errors
    /// [`FsError::Offline`], or the server doesn't answer.
    pub fn home(&self) -> Result<PathBuf, FsError> {
        self.with(SftpFs::home)
    }

    /// For the folder picker: the canonical form of `path` and the names of the
    /// folders in it (symlinks to folders count, wherever they lead: picking is
    /// browsing the whole server, like the system folder picker here).
    ///
    /// # Errors
    /// [`FsError::NotFound`], [`FsError::NotAFolder`], [`FsError::Offline`]…
    pub fn folders(&self, path: &Path) -> Result<(PathBuf, Vec<String>), FsError> {
        self.with(|sftp| {
            let folder = sftp.open_root(path)?;
            // "/" as the root: every link is inside it, so its target's kind counts.
            let listing = sftp.list_dir(Path::new("/"), &folder)?;
            let names = listing.entries.into_iter();
            let folders = names.filter(|entry| entry.kind == EntryKind::Dir);
            Ok((folder, folders.map(|entry| entry.name).collect()))
        })
    }

    fn git(&self) -> Result<RemoteGit, GitError> {
        let (connection, sftp) = self
            .manager
            .sftp(self.id, &self.runtime)
            .map_err(|error| GitError::Io(std::io::Error::other(error.to_string())))?;
        Ok(RemoteGit::new(connection, sftp, self.runtime.clone()))
    }
}

impl FileSystem for ServerFiles {
    fn open_root(&self, path: &Path) -> Result<PathBuf, FsError> {
        self.with(|sftp| sftp.open_root(path))
    }

    fn resolve(&self, root: &Path, rel: &str) -> Result<PathBuf, FsError> {
        self.with(|sftp| sftp.resolve(root, rel))
    }

    fn list_dir(&self, root: &Path, dir: &Path) -> Result<DirListing, FsError> {
        self.with(|sftp| sftp.list_dir(root, dir))
    }

    fn stat(&self, path: &Path) -> Result<FsStat, FsError> {
        self.with(|sftp| sftp.stat(path))
    }

    fn read_file(
        &self,
        path: &Path,
        mode: ReadMode,
        known: Option<FileVersion>,
    ) -> Result<FileRead, FsError> {
        self.with(|sftp| sftp.read_file(path, mode, known))
    }

    fn read_image(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        self.with(|sftp| sftp.read_image(path))
    }

    fn watch(&self, on_change: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError> {
        // Rounds while the connection is down fail and change nothing (decision #195).
        let scanner = Box::new(self.clone());
        Ok(Box::new(PollWatch::start(
            scanner,
            PollTiming::default(),
            on_change,
        )?))
    }
}

impl DirScanner for ServerFiles {
    fn scan(&self, dirs: &[PathBuf]) -> Vec<Result<DirSnapshot, FsError>> {
        match self.manager.sftp(self.id, &self.runtime) {
            Ok((_, sftp)) => {
                let found = sftp.scanner().scan(dirs);
                // A dead channel (sftp-server ended, a timeout): the next round
                // opens a new one, like `with` does.
                if found.iter().any(|dir| matches!(dir, Err(FsError::Io(_)))) {
                    self.manager.forget_sftp(self.id, &sftp);
                }
                found
            }
            Err(error) => dirs
                .iter()
                .map(|_| {
                    Err(match error {
                        FsError::Offline => FsError::Offline,
                        _ => FsError::Watch(error.to_string()),
                    })
                })
                .collect(),
        }
    }
}

impl GitStatusProvider for ServerFiles {
    fn repo(&self, dir: &Path) -> Result<Option<RepoInfo>, GitError> {
        self.git()?.repo(dir)
    }

    fn status(&self, dir: &Path) -> Result<GitStatus, GitError> {
        self.git()?.status(dir)
    }

    fn current_git_dir(&self, root: &Path, known: Option<&Path>) -> Option<PathBuf> {
        match self.git() {
            Ok(git) => git.current_git_dir(root, known),
            // Can't look now: keep what was known.
            Err(_) => known.map(Path::to_path_buf),
        }
    }
}
