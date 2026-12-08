//! `Place`: the daemon's lock and socket. Somebody can delete or replace these files
//! while it runs (`rm -rf ~/.aterm`, then a new install).

use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use crate::error::{Context, HelperError};
use crate::paths::Paths;

const ONLY_USER: u32 = 0o600;

/// Device and number of a file. Nobody else gets them as long as we have it open.
type FileId = (u64, u64);

/// See the module docs.
pub struct Place {
    paths: Paths,
    /// Stays locked until it is dropped, also when the daemon crashes.
    lock: File,
    listener: UnixListener,
    socket: FileId,
}

impl Place {
    /// `None`: another daemon has it.
    pub fn take(paths: Paths) -> Result<Option<Self>, HelperError> {
        let Some(lock) = lock(&paths.lock)? else {
            return Ok(None);
        };
        let (listener, socket) = listen(&paths.socket)?;
        Ok(Some(Self {
            paths,
            lock,
            listener,
            socket,
        }))
    }

    /// Where apps arrive.
    pub fn listener(&self) -> &UnixListener {
        &self.listener
    }

    /// Is the lock still in its place? If not, the socket can belong to another daemon.
    pub fn is_ours(&self) -> bool {
        is_file(&self.lock, &self.paths.lock)
    }

    /// Can apps find the socket?
    pub fn is_reachable(&self) -> bool {
        id_of(&self.paths.socket) == Some(self.socket)
    }

    /// Opens the socket again. Only if the place is ours.
    pub fn listen_again(&mut self) -> Result<(), HelperError> {
        (self.listener, self.socket) = listen(&self.paths.socket)?;
        Ok(())
    }

    /// Removes the socket, if it is ours. Returns the apps that were quicker.
    pub fn close(&self) -> Result<Vec<UnixStream>, HelperError> {
        if self.is_ours() && self.is_reachable() {
            fs::remove_file(&self.paths.socket).context("couldn't remove the socket")?;
        }
        let mut waiting = Vec::new();
        while let Ok(socket) = accept(&self.listener) {
            waiting.push(socket);
        }
        Ok(waiting)
    }
}

/// The next app that waits; `WouldBlock` if there is none.
pub fn accept(listener: &UnixListener) -> std::io::Result<UnixStream> {
    let (socket, _) = listener.accept()?;
    socket.set_nonblocking(false)?;
    Ok(socket)
}

fn id_of(path: &Path) -> Option<FileId> {
    let found = fs::symlink_metadata(path).ok()?;
    Some((found.dev(), found.ino()))
}

fn is_file(file: &File, path: &Path) -> bool {
    let id = file.metadata().map(|found| (found.dev(), found.ino()));
    id.is_ok_and(|id| id_of(path) == Some(id))
}

fn lock(path: &Path) -> Result<Option<File>, HelperError> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(ONLY_USER)
        .open(path)
        .context("couldn't open the lock file")?;
    match file.try_lock() {
        // Deleted between opening and locking: then it protects nothing.
        Ok(()) => Ok(is_file(&file, path).then_some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error).context("couldn't lock"),
    }
}

/// Only with the lock: a socket that is there belongs to a daemon that is gone.
fn listen(path: &Path) -> Result<(UnixListener, FileId), HelperError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(error).context("couldn't remove the old socket");
        }
        _ => {}
    }
    let listener = UnixListener::bind(path).context("couldn't open the socket")?;
    fs::set_permissions(path, Permissions::from_mode(ONLY_USER))
        .context("couldn't protect the socket")?;
    listener
        .set_nonblocking(true)
        .context("couldn't use the socket")?;
    let found = fs::symlink_metadata(path).context("couldn't check the socket")?;
    Ok((listener, (found.dev(), found.ino())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(folder: &Path) -> Paths {
        Paths {
            socket: folder.join("sock"),
            lock: folder.join("lock"),
        }
    }

    /// Finding 7 of the review: only the first one was served.
    #[test]
    fn all_apps_that_were_quicker_are_found() {
        let temp = tempfile::tempdir().unwrap();
        let paths = paths(temp.path());
        let place = Place::take(paths.clone()).unwrap().unwrap();
        let apps = [(); 3].map(|()| UnixStream::connect(&paths.socket).unwrap());
        assert_eq!(place.close().unwrap().len(), apps.len());
        assert!(!paths.socket.exists());
    }

    #[test]
    fn the_files_of_another_daemon_stay() {
        let temp = tempfile::tempdir().unwrap();
        let paths = paths(temp.path());
        let old = Place::take(paths.clone()).unwrap().unwrap();
        assert!(Place::take(paths.clone()).unwrap().is_none());
        fs::remove_file(&paths.lock).unwrap();
        fs::remove_file(&paths.socket).unwrap();
        assert!(!old.is_ours() && !old.is_reachable());
        let new = Place::take(paths).unwrap().unwrap();
        old.close().unwrap();
        assert!(new.is_ours() && new.is_reachable());
    }
}
