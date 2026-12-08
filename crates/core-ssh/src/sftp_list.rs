//! Folder listings over SFTP with many requests on their way at once.
//!
//! A server answers a listing in parts (OpenSSH: 100 names each), and asking
//! for one part after the other costs a round trip each: 50 for a 5k-file
//! folder, seconds on a slow line. The parts of one open folder may be asked
//! for together; the server answers them in turn and says "end" after the last.

use std::collections::HashSet;
use std::sync::Arc;

use core_common::limits::SSH_SFTP_READDIR_IN_FLIGHT;
use core_fs::name_text;
use russh_sftp::client::RawSftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, SftpHandle, SftpString, StatusCode};
use tokio::task::JoinSet;

/// One listed name and what the server says about it.
pub(crate) struct Listed {
    /// As text, like core-fs shows it ([`name_text`]).
    pub name: String,
    /// The text is the real name (valid UTF-8): the entry can be opened.
    pub valid: bool,
    /// With lstat: a symlink is not followed.
    pub attrs: FileAttributes,
}

/// The names in the folder `path` (without `.` and `..`), in no order.
pub(crate) async fn list_dir(
    sftp: &Arc<RawSftpSession>,
    path: SftpString,
) -> Result<Vec<Listed>, SftpError> {
    let handle = sftp.opendir(path).await?.handle;
    let listed = read_all(sftp, &handle).await;
    // Whatever the listing said: a failed close changes nothing for it.
    if let Err(error) = sftp.close(handle).await {
        tracing::debug!(%error, "couldn't close a server folder");
    }
    listed
}

async fn read_all(
    sftp: &Arc<RawSftpSession>,
    handle: &SftpHandle,
) -> Result<Vec<Listed>, SftpError> {
    let ask = |asking: &mut JoinSet<_>| {
        let (sftp, handle) = (Arc::clone(sftp), handle.clone());
        asking.spawn(async move { sftp.readdir(handle).await });
    };
    let mut asking = JoinSet::new();
    for _ in 0..SSH_SFTP_READDIR_IN_FLIGHT {
        ask(&mut asking);
    }
    let (mut listed, mut seen, mut ended) = (Vec::new(), HashSet::new(), false);
    while let Some(joined) = asking.join_next().await {
        let answer = joined.map_err(|error| SftpError::UnexpectedBehavior(error.to_string()))?;
        match answer {
            Ok(part) => {
                for file in part.files {
                    let (name, valid) = name_text(file.filename.as_bytes());
                    // A server that answers in parallel could send a part twice.
                    if name != "." && name != ".." && seen.insert(name.clone()) {
                        let attrs = file.attrs;
                        listed.push(Listed { name, valid, attrs });
                    }
                }
                if !ended {
                    ask(&mut asking);
                }
            }
            Err(SftpError::Status(status)) if status.status_code == StatusCode::Eof => ended = true,
            // The rest are dropped (and cancelled) with `asking`.
            Err(error) => return Err(error),
        }
    }
    Ok(listed)
}
