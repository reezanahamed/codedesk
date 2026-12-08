//! The helper's part of [`ConnectionManager`].

use std::sync::Arc;

use core_common::{ConnectionId, SessionId};
use tokio::runtime::Handle;

use super::{ConnectionManager, ConnectionState, info};
use crate::connection::Connection;
use crate::error::SshError;
use crate::helper::link::Link;
use crate::helper::{HelperPty, ReplaySink, RunningSession, Wanted};
use crate::prompt::Prompter;

impl ConnectionManager {
    /// A terminal that keeps running when the connection breaks. `session` is its id
    /// here and on the server. `runtime`: where the connection was made.
    pub fn helper_pty(
        &self,
        id: ConnectionId,
        runtime: Handle,
        session: SessionId,
        wanted: Wanted,
        on_replay: ReplaySink,
    ) -> Result<HelperPty, SshError> {
        Ok(HelperPty {
            link: self.link(id)?,
            runtime,
            session,
            wanted,
            on_replay,
        })
    }

    /// Programs on the server that aren't shown here, oldest first.
    pub async fn running_sessions(
        &self,
        id: ConnectionId,
    ) -> Result<Vec<RunningSession>, SshError> {
        self.link(id)?.list().await
    }

    /// Ends a program that isn't shown here.
    pub fn stop_session(&self, id: ConnectionId, session: SessionId) -> Result<(), SshError> {
        self.link(id)?.stop(session)
    }

    /// The user wants the helper after all: asks, installs, reports the new state.
    pub async fn install_helper(&self, id: ConnectionId) -> Result<(), SshError> {
        let (link, connection, host) = {
            let entries = self.lock();
            let entry = entries.get(&id).ok_or(SshError::NotConnected)?;
            let connection = entry.connection.clone().ok_or(SshError::NotConnected)?;
            (Arc::clone(&entry.link), connection, entry.host.clone())
        };
        link.reconsider();
        let prompter = self.0.events.prompter(&host);
        self.set_up_helper(&link, &connection, prompter.as_ref())
            .await?;
        if let Some(entry) = self.lock().get(&id)
            && entry.state == ConnectionState::Connected
        {
            self.0.events.state(info(id, entry));
        }
        Ok(())
    }

    /// Takes the helper off the server of a connected connection (see
    /// `Link::remove`) and reports the new state.
    pub async fn remove_helper(&self, id: ConnectionId) -> Result<(), SshError> {
        let (link, connection) = {
            let entries = self.lock();
            let entry = entries.get(&id).ok_or(SshError::NotConnected)?;
            let connection = entry.connection.clone().ok_or(SshError::NotConnected)?;
            (Arc::clone(&entry.link), connection)
        };
        let removed = link.remove(&connection).await;
        // Only a live connection reports: a broken one reports by itself.
        if let Some(entry) = self.lock().get(&id)
            && entry.state == ConnectionState::Connected
        {
            self.0.events.state(info(id, entry));
        }
        removed
    }

    /// Before the connection counts as made, so that terminals find the helper ready.
    pub(super) async fn set_up_helper(
        &self,
        link: &Arc<Link>,
        connection: &Connection,
        prompter: &dyn Prompter,
    ) -> Result<(), SshError> {
        let events = &self.0.events;
        let (policy, binaries) = (events.helper_policy(), events.helper_binaries());
        tokio::select! {
            ready = link.set_up(connection, prompter, policy, binaries) => ready,
            () = connection.closed() => Err(SshError::Protocol("the connection ended".into())),
        }
    }

    fn link(&self, id: ConnectionId) -> Result<Arc<Link>, SshError> {
        let entries = self.lock();
        let entry = entries.get(&id).ok_or(SshError::NotConnected)?;
        Ok(Arc::clone(&entry.link))
    }
}
