//! Recent folders on servers (Phase 10, decision #198): one list for all
//! servers in the [`StateStore`], for the server folder picker and the welcome
//! screen. Not checked for existence: the server may be off.

use core_common::HostId;
use core_common::limits::RECENT_SERVER_FOLDERS_MAX;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ConfigError;
use crate::store::{StateStore, list_or_empty};

/// State key of the recent server folders (newest first).
pub const RECENT_SERVER_FOLDERS_KEY: &str = "recent_server_folders";

/// One folder a server tab was opened in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentServerFolder {
    /// The saved host.
    pub host_id: HostId,
    /// Absolute, canonical path on the server.
    pub path: String,
    /// When a tab was last opened in it (Unix time, milliseconds).
    pub opened_at: u64,
}

/// Recent server folders on top of a [`StateStore`].
#[derive(Debug, Clone, Copy)]
pub struct ServerFolderHistory<'a> {
    store: &'a StateStore,
}

impl<'a> ServerFolderHistory<'a> {
    /// The history kept in `store`.
    #[must_use]
    pub fn new(store: &'a StateStore) -> Self {
        Self { store }
    }

    /// All recent server folders, newest first.
    ///
    /// # Errors
    /// The state file can't be read.
    pub fn recent(&self) -> Result<Vec<RecentServerFolder>, ConfigError> {
        Ok(parse(self.store.get(RECENT_SERVER_FOLDERS_KEY)?.as_ref()))
    }

    /// A server tab was opened in `path` (canonical) on `host`: it becomes the
    /// newest entry. Returns the new list.
    ///
    /// # Errors
    /// The state file can't be written.
    pub fn open(
        &self,
        host_id: HostId,
        path: String,
        now_ms: u64,
    ) -> Result<Vec<RecentServerFolder>, ConfigError> {
        let entry = RecentServerFolder {
            host_id,
            path,
            opened_at: now_ms,
        };
        self.store.update(RECENT_SERVER_FOLDERS_KEY, |stored| {
            let mut list = parse(stored);
            list.retain(|item| (item.host_id, &item.path) != (entry.host_id, &entry.path));
            list.insert(0, entry);
            list.truncate(RECENT_SERVER_FOLDERS_MAX);
            Ok(serde_json::to_value(list)?)
        })?;
        self.recent()
    }
}

/// The stored list; an invalid one is ignored (replaced on the next `open`).
fn parse(value: Option<&Value>) -> Vec<RecentServerFolder> {
    list_or_empty(value, "recent server folders")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_one_entry_per_host_and_path_limited() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let history = ServerFolderHistory::new(&store);
        let (prod, dev) = (HostId::new(), HostId::new());
        history.open(prod, "/var/www/shop".into(), 1).unwrap();
        history.open(dev, "/var/www/shop".into(), 2).unwrap();
        let list = history.open(prod, "/var/www/shop".into(), 3).unwrap();
        let seen: Vec<(HostId, u64)> = list
            .iter()
            .map(|item| (item.host_id, item.opened_at))
            .collect();
        assert_eq!(seen, [(prod, 3), (dev, 2)]);
        for at in 0..30 {
            history.open(prod, format!("/srv/{at}"), 10 + at).unwrap();
        }
        let list = history.recent().unwrap();
        assert_eq!(list.len(), RECENT_SERVER_FOLDERS_MAX);
        assert_eq!(list[0].path, "/srv/29");
    }

    #[test]
    fn an_invalid_list_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        store
            .set(RECENT_SERVER_FOLDERS_KEY, serde_json::json!("nonsense"))
            .unwrap();
        assert!(
            ServerFolderHistory::new(&store)
                .recent()
                .unwrap()
                .is_empty()
        );
    }
}
