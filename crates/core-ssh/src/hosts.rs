//! Saved SSH hosts. They hold no secrets.

use core_common::HostId;
use core_common::limits::{SSH_FIELD_MAX_CHARS, SSH_HOSTS_MAX};
use core_config::StateStore;
use serde::{Deserialize, Serialize};

use crate::error::SshError;
use crate::secrets::{SecretKey, SecretStore};

/// State key of the saved hosts.
pub const SSH_HOSTS_KEY: &str = "ssh_hosts";

/// Port used when none is given.
pub const DEFAULT_PORT: u16 = 22;

/// How to log in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AuthMethod {
    /// Keys of the running SSH agent.
    Agent,
    /// A private key file (`~/` is allowed).
    Key {
        /// Path of the private key.
        path: String,
    },
    /// Password, or other questions of the server.
    Password,
}

/// One saved server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHost {
    /// Stays the same when the host is edited.
    pub id: HostId,
    /// Name shown in the app.
    pub name: String,
    /// Host name or IP address.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// User on the server.
    pub user: String,
    /// How to log in.
    pub auth: AuthMethod,
}

impl SshHost {
    /// The host with spaces around its fields removed, if every field is usable.
    pub fn checked(mut self) -> Result<Self, SshError> {
        for (label, value) in [
            ("Name", &mut self.name),
            ("Host", &mut self.host),
            ("User", &mut self.user),
        ] {
            *value = check_field(label, value)?;
        }
        for (label, value) in [("Host", &self.host), ("User", &self.user)] {
            if value.contains(char::is_whitespace) || value.starts_with('-') {
                return Err(SshError::InvalidHost(format!("{label} is not valid.")));
            }
        }
        // These characters have a meaning in `known_hosts`.
        if self
            .host
            .contains([',', '*', '?', '!', '|', '#', '@', '[', ']'])
        {
            return Err(SshError::InvalidHost("Host is not valid.".into()));
        }
        if self.port == 0 {
            return Err(SshError::InvalidHost("Port must be 1 to 65535.".into()));
        }
        if let AuthMethod::Key { path } = &mut self.auth {
            *path = check_field("Key file", path)?;
        }
        Ok(self)
    }
}

fn check_field(label: &str, value: &str) -> Result<String, SshError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(SshError::InvalidHost(format!("{label} is missing.")));
    }
    if value.chars().count() > SSH_FIELD_MAX_CHARS || value.contains(char::is_control) {
        return Err(SshError::InvalidHost(format!("{label} is not valid.")));
    }
    Ok(value.to_owned())
}

/// The saved hosts, on top of a [`StateStore`].
#[derive(Debug, Clone, Copy)]
pub struct HostStore<'a> {
    store: &'a StateStore,
}

impl<'a> HostStore<'a> {
    /// Hosts kept in `store`.
    #[must_use]
    pub fn new(store: &'a StateStore) -> Self {
        Self { store }
    }

    /// All hosts, in the order they were added. An entry that can't be read is an
    /// error, so that saving can never drop hosts silently.
    pub fn list(&self) -> Result<Vec<SshHost>, SshError> {
        parse(self.store.get(SSH_HOSTS_KEY)?.as_ref()).map_err(Into::into)
    }

    /// The host with this id, checked again like a saved one: `state.json` may
    /// have been edited by hand, and a host name with a line break would add a
    /// trusted line to `known_hosts` (12.18).
    pub fn get(&self, id: HostId) -> Result<SshHost, SshError> {
        self.list()?
            .into_iter()
            .find(|host| host.id == id)
            .ok_or(SshError::HostNotFound)?
            .checked()
    }

    /// Adds the host, or replaces the one with the same id.
    pub fn save(&self, host: SshHost) -> Result<SshHost, SshError> {
        let host = host.checked()?;
        let saved = host.clone();
        let mut full = false;
        self.store.update(SSH_HOSTS_KEY, |old| {
            let mut hosts = parse(old)?;
            match hosts.iter().position(|other| other.id == host.id) {
                Some(index) => hosts[index] = host,
                None if hosts.len() < SSH_HOSTS_MAX => hosts.push(host),
                None => full = true,
            }
            Ok(serde_json::to_value(hosts)?)
        })?;
        if full {
            return Err(SshError::InvalidHost("Too many saved servers.".into()));
        }
        Ok(saved)
    }

    /// Removes the host; nothing happens if it is already gone.
    pub fn remove(&self, id: HostId) -> Result<(), SshError> {
        self.store.update(SSH_HOSTS_KEY, |old| {
            let mut hosts = parse(old)?;
            hosts.retain(|host| host.id != id);
            Ok(serde_json::to_value(hosts)?)
        })?;
        Ok(())
    }
}

impl SshHost {
    /// The same user on the same server; name and login may differ.
    pub(crate) fn same_target(&self, other: &Self) -> bool {
        SecretKey::password(self) == SecretKey::password(other)
    }
}

/// Forgets the saved password of `old`, a host that was removed or edited, unless
/// another host in `hosts` still uses it.
pub fn forget_unused_password(old: &SshHost, hosts: &[SshHost], secrets: &dyn SecretStore) {
    let key = SecretKey::password(old);
    if !hosts.iter().any(|host| SecretKey::password(host) == key) {
        secrets.remove(&key);
    }
}

fn parse(value: Option<&serde_json::Value>) -> Result<Vec<SshHost>, core_config::ConfigError> {
    match value {
        Some(value) => Ok(Vec::deserialize(value)?),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str) -> SshHost {
        SshHost {
            id: HostId::new(),
            name: name.into(),
            host: "203.0.113.10".into(),
            port: DEFAULT_PORT,
            user: "dev".into(),
            auth: AuthMethod::Key {
                path: "~/.ssh/id_ed25519".into(),
            },
        }
    }

    #[test]
    fn saves_edits_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let hosts = HostStore::new(&store);
        let a = hosts.save(host(" prod ")).unwrap();
        assert_eq!(a.name, "prod");
        let b = hosts.save(host("pi")).unwrap();
        let edited = SshHost {
            port: 2222,
            ..a.clone()
        };
        hosts.save(edited.clone()).unwrap();

        let reopened = StateStore::open(dir.path()).unwrap();
        let hosts = HostStore::new(&reopened);
        assert_eq!(hosts.list().unwrap(), vec![edited.clone(), b.clone()]);
        assert_eq!(hosts.get(a.id).unwrap(), edited);
        hosts.remove(a.id).unwrap();
        hosts.remove(a.id).unwrap();
        assert_eq!(hosts.list().unwrap(), vec![b]);
        assert!(matches!(hosts.get(a.id), Err(SshError::HostNotFound)));
    }

    #[test]
    fn rejects_unusable_fields() {
        let bad = |change: fn(&mut SshHost)| {
            let mut host = host("x");
            change(&mut host);
            host.checked().is_err()
        };
        assert!(bad(|h| h.name = "  ".into()));
        assert!(bad(|h| h.host = "a b".into()));
        assert!(bad(|h| h.host = "-oProxyCommand=x".into()));
        assert!(bad(|h| h.host = "a,b".into()));
        assert!(bad(|h| h.host = "a\nb".into()));
        assert!(bad(|h| h.user = String::new()));
        assert!(bad(|h| h.port = 0));
        assert!(bad(|h| h.auth = AuthMethod::Key { path: " ".into() }));
        assert!(host("x").checked().is_ok());
    }

    #[test]
    fn unreadable_list_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let newer = serde_json::json!([{ "from": "a newer version" }]);
        store.set(SSH_HOSTS_KEY, newer.clone()).unwrap();
        assert!(HostStore::new(&store).save(host("x")).is_err());
        assert_eq!(store.get(SSH_HOSTS_KEY).unwrap(), Some(newer));
    }

    #[test]
    fn a_hand_edited_host_is_checked_before_use() {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path()).unwrap();
        let mut bad = host("x");
        bad.host = "a\nevil ssh-ed25519 AAAA".into();
        store
            .set(SSH_HOSTS_KEY, serde_json::json!([bad.clone()]))
            .unwrap();
        assert!(matches!(
            HostStore::new(&store).get(bad.id),
            Err(SshError::InvalidHost(_))
        ));
    }

    #[test]
    fn json_is_camel_case() {
        let json = serde_json::to_value(host("x")).unwrap();
        assert_eq!(
            json["auth"],
            serde_json::json!({ "kind": "key", "path": "~/.ssh/id_ed25519" })
        );
    }
}
