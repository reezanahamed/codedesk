//! Servers where the app has seen its helper running (Settings → SSH lists
//! them with **Remove**). Kept in the [`StateStore`]; one entry per saved host.

use core_common::HostId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ConfigError;
use crate::store::{StateStore, list_or_empty};

/// State key of the list (sorted by name).
pub const HELPER_HOSTS_KEY: &str = "helper_hosts";

/// A saved host with the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperHost {
    /// The saved host.
    pub host_id: HostId,
    /// Its name when the helper was last seen.
    pub name: String,
    /// The helper version the app used there.
    pub version: String,
}

/// The list on top of a [`StateStore`].
#[derive(Debug, Clone, Copy)]
pub struct HelperHosts<'a> {
    store: &'a StateStore,
}

impl<'a> HelperHosts<'a> {
    /// The list kept in `store`.
    #[must_use]
    pub fn new(store: &'a StateStore) -> Self {
        Self { store }
    }

    /// All hosts with the helper, by name.
    ///
    /// # Errors
    /// The state file can't be read.
    pub fn list(&self) -> Result<Vec<HelperHost>, ConfigError> {
        Ok(parse(self.store.get(HELPER_HOSTS_KEY)?.as_ref()))
    }

    /// The helper runs on `host`. Writes only when something changed: this is
    /// called on every connection state.
    ///
    /// # Errors
    /// The state file can't be written.
    pub fn seen(&self, host: HelperHost) -> Result<(), ConfigError> {
        if self.list()?.contains(&host) {
            return Ok(());
        }
        self.change(|list| {
            list.retain(|item| item.host_id != host.host_id);
            list.push(host);
        })
    }

    /// The helper was taken off `host_id` (or the host was deleted).
    ///
    /// # Errors
    /// The state file can't be written.
    pub fn forget(&self, host_id: HostId) -> Result<(), ConfigError> {
        if !self.list()?.iter().any(|item| item.host_id == host_id) {
            return Ok(());
        }
        self.change(|list| list.retain(|item| item.host_id != host_id))
    }

    fn change(&self, edit: impl FnOnce(&mut Vec<HelperHost>)) -> Result<(), ConfigError> {
        self.store.update(HELPER_HOSTS_KEY, |stored| {
            let mut list = parse(stored);
            edit(&mut list);
            list.sort_by_key(|item| item.name.to_lowercase());
            Ok(serde_json::to_value(list)?)
        })
    }
}

/// The stored list; an invalid one counts as empty.
fn parse(value: Option<&Value>) -> Vec<HelperHost> {
    list_or_empty(value, "helper hosts")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn host(id: HostId, name: &str, version: &str) -> HelperHost {
        HelperHost {
            host_id: id,
            name: name.to_owned(),
            version: version.to_owned(),
        }
    }

    #[test]
    fn seen_adds_once_updates_and_sorts_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let hosts = HelperHosts::new(&store);
        let (prod, dev) = (HostId::new(), HostId::new());
        hosts.seen(host(prod, "prod", "0.5.0")).unwrap();
        hosts.seen(host(dev, "Dev", "0.5.0")).unwrap();
        hosts.seen(host(prod, "prod", "0.6.0")).unwrap();
        let names: Vec<_> = hosts
            .list()
            .unwrap()
            .into_iter()
            .map(|h| (h.name, h.version))
            .collect();
        assert_eq!(
            names,
            [
                ("Dev".to_owned(), "0.5.0".to_owned()),
                ("prod".to_owned(), "0.6.0".to_owned())
            ]
        );
    }

    #[test]
    fn forget_removes_and_bad_data_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let hosts = HelperHosts::new(&store);
        let prod = HostId::new();
        hosts.seen(host(prod, "prod", "0.5.0")).unwrap();
        hosts.forget(prod).unwrap();
        hosts.forget(HostId::new()).unwrap();
        assert!(hosts.list().unwrap().is_empty());
        store.set(HELPER_HOSTS_KEY, json!("nope")).unwrap();
        assert!(hosts.list().unwrap().is_empty());
    }
}
