//! Lists server folders for the polling watch (decision #195): several at a
//! time, so many open folders don't wait for each other on a slow line.

use std::path::PathBuf;
use std::sync::Arc;

use core_common::limits::FS_POLL_CONCURRENCY;
use core_fs::{DirScanner, DirSnapshot, EntryStamp, FsError};
use russh_sftp::client::RawSftpSession;
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::sftp_fs::{fs_error, kind_of, modified_ms, sftp_path};
use crate::sftp_list::{self, Listed};

/// The [`DirScanner`] of [`crate::SftpFs`]: shares its listing channel.
pub(crate) struct SftpScanner {
    sftp: Arc<RawSftpSession>,
    runtime: Handle,
}

impl SftpScanner {
    pub(crate) fn new(sftp: Arc<RawSftpSession>, runtime: Handle) -> Self {
        Self { sftp, runtime }
    }
}

impl DirScanner for SftpScanner {
    fn scan(&self, dirs: &[PathBuf]) -> Vec<Result<DirSnapshot, FsError>> {
        let limit = Arc::new(Semaphore::new(FS_POLL_CONCURRENCY));
        let mut results: Vec<Result<DirSnapshot, FsError>> = dirs
            .iter()
            .map(|_| Err(FsError::Watch("not listed".into())))
            .collect();
        self.runtime.block_on(async {
            let mut listings = JoinSet::new();
            for (index, dir) in dirs.iter().enumerate() {
                let (sftp, limit, path) =
                    (Arc::clone(&self.sftp), Arc::clone(&limit), sftp_path(dir));
                listings.spawn(async move {
                    // Never closed, so a permit always comes.
                    let _permit = limit.acquire_owned().await;
                    (index, sftp_list::list_dir(&sftp, path).await)
                });
            }
            while let Some(joined) = listings.join_next().await {
                // A listing task can only end by finishing (nothing aborts or panics there).
                let Ok((index, listed)) = joined else {
                    continue;
                };
                results[index] = listed.map_err(fs_error).map(|entries| {
                    entries
                        .into_iter()
                        .map(|Listed { name, attrs, .. }| {
                            let stamp = EntryStamp {
                                // Listed with lstat: a symlink is `Other`, not followed.
                                kind: kind_of(attrs.file_type()),
                                size: attrs.len(),
                                modified_ms: modified_ms(&attrs),
                            };
                            (name, stamp)
                        })
                        .collect()
                });
            }
        });
        results
    }
}
