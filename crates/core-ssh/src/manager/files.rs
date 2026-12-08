//! The files' part of [`ConnectionManager`]: one SFTP channel per connection,
//! opened when first needed and again after a reconnect.

use std::sync::Arc;

use core_common::ConnectionId;
use core_fs::FsError;
use tokio::runtime::Handle;

use super::ConnectionManager;
use crate::connection::Connection;
use crate::server_files::ServerFiles;
use crate::sftp_fs::SftpFs;

impl ConnectionManager {
    /// Files and git of the server of `id`, whatever happens to the connection
    /// later. `runtime`: where the connection was made.
    #[must_use]
    pub fn files(&self, id: ConnectionId, runtime: Handle) -> ServerFiles {
        ServerFiles::new(self.clone(), id, runtime)
    }

    /// The connection of now and its SFTP channel. Blocking (may open the channel).
    ///
    /// # Errors
    /// [`FsError::Offline`] while there is no connection or SFTP can't start.
    pub(crate) fn sftp(
        &self,
        id: ConnectionId,
        runtime: &Handle,
    ) -> Result<(Arc<Connection>, Arc<SftpFs>), FsError> {
        let connection = {
            let entries = self.lock();
            let entry = entries.get(&id).ok_or(FsError::Offline)?;
            let connection = entry.connection.clone().ok_or(FsError::Offline)?;
            if let Some(sftp) = &entry.sftp {
                return Ok((connection, Arc::clone(sftp)));
            }
            connection
        };
        // Not under the lock: it waits for the server.
        let opened = runtime.block_on(SftpFs::open(&connection, runtime.clone()));
        let sftp = Arc::new(opened.map_err(|error| {
            tracing::debug!(%error, "couldn't open SFTP");
            FsError::Offline
        })?);
        let mut entries = self.lock();
        let entry = entries.get_mut(&id).ok_or(FsError::Offline)?;
        let current = entry.connection.as_ref();
        if !current.is_some_and(|current| Arc::ptr_eq(current, &connection)) {
            // Reconnected meanwhile: this channel is of the old connection.
            return Err(FsError::Offline);
        }
        // Two callers may have opened one at the same time: keep the first.
        let sftp = Arc::clone(entry.sftp.get_or_insert(sftp));
        Ok((connection, sftp))
    }

    /// `sftp` failed in a way that may be the channel itself: the next call opens
    /// a new one (if it is still the stored one).
    pub(crate) fn forget_sftp(&self, id: ConnectionId, sftp: &Arc<SftpFs>) {
        if let Some(entry) = self.lock().get_mut(&id)
            && entry
                .sftp
                .as_ref()
                .is_some_and(|stored| Arc::ptr_eq(stored, sftp))
        {
            entry.sftp = None;
        }
    }
}
