//! Errors from the file system layer.

use std::io;

use core_common::ErrorCode;
use thiserror::Error;

/// Something went wrong listing or watching files.
///
/// Messages leave out full paths on purpose: they can end up in logs and toasts,
/// and the UI already knows which folder it asked for.
#[derive(Debug, Error)]
pub enum FsError {
    /// The path doesn't exist (any more).
    #[error("the file or folder doesn't exist")]
    NotFound,

    /// A folder was expected but the path is something else.
    #[error("not a folder")]
    NotAFolder,

    /// A regular file was expected but the path is a folder, socket, device…
    #[error("not a regular file")]
    NotAFile,

    /// An image was expected but the file isn't one (any more) or is too big.
    #[error("not an image that can be shown")]
    NotAnImage,

    /// The path leads outside the opened folder (`..`, an absolute path, or a
    /// symlink pointing elsewhere). Tech-spec §7: every path stays inside an opened root.
    #[error("the path is outside the opened folder")]
    OutsideRoot,

    /// The folder was never opened (no tab watches it), so its files can't be read.
    #[error("this folder isn't open in any tab")]
    RootNotOpen,

    /// The path text is not usable (contains a NUL byte, or is absolute where a
    /// relative path is expected).
    #[error("invalid path")]
    InvalidPath,

    /// The OS refused access.
    #[error("permission denied")]
    PermissionDenied,

    /// The folder is on a server that can't be reached right now (the
    /// connection is down or reconnecting).
    #[error("the server can't be reached right now")]
    Offline,

    /// The action needs the file on this computer (the system file manager,
    /// another app), but it is on a server.
    #[error("only possible for files on this computer")]
    NotLocal,

    /// Starting or changing a file watch failed (e.g. the inotify watch limit).
    #[error("couldn't watch the folder for changes: {0}")]
    Watch(String),

    /// Any other OS error.
    #[error("file system error: {0}")]
    Io(io::Error),
}

impl From<io::Error> for FsError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::NotADirectory => Self::NotAFolder,
            _ => Self::Io(error),
        }
    }
}

impl ErrorCode for FsError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "fs_not_found",
            Self::NotAFolder => "fs_not_a_folder",
            Self::NotAFile => "fs_not_a_file",
            Self::NotAnImage => "fs_not_an_image",
            Self::OutsideRoot => "fs_outside_root",
            Self::RootNotOpen => "fs_root_not_open",
            Self::InvalidPath => "fs_invalid_path",
            Self::PermissionDenied => "fs_permission_denied",
            Self::Offline => "fs_offline",
            Self::NotLocal => "fs_not_local",
            Self::Watch(_) => "fs_watch",
            Self::Io(_) => "fs_io",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_map_to_stable_codes() {
        let code = |kind| FsError::from(io::Error::from(kind)).code();
        assert_eq!(code(io::ErrorKind::NotFound), "fs_not_found");
        assert_eq!(
            code(io::ErrorKind::PermissionDenied),
            "fs_permission_denied"
        );
        assert_eq!(code(io::ErrorKind::NotADirectory), "fs_not_a_folder");
        assert_eq!(code(io::ErrorKind::Other), "fs_io");
    }
}
