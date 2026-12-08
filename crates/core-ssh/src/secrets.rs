//! Saved passwords and passphrases: only in the system keychain, never in a file.

use crate::hosts::SshHost;
use crate::prompt::Secret;

/// Name of the app's entries in the keychain. Must not change: saved secrets
/// would not be found any more. So it keeps the app id of the old name
/// "aterminal" (decision #251); users don't see it.
const SERVICE: &str = "dev.aterminal.desktop";

/// Which secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SecretKey {
    /// Password for `user@host:port`. Not for a saved host's id: after an edit the old
    /// server's password would go to the new one.
    Password(String),
    /// Passphrase of the key file with this full path.
    Passphrase(String),
}

impl SecretKey {
    /// The password for this host's user and address.
    #[must_use]
    pub fn password(host: &SshHost) -> Self {
        let address = host.host.to_ascii_lowercase();
        Self::Password(format!("{}@{address}:{}", host.user, host.port))
    }

    fn entry(&self) -> String {
        match self {
            Self::Password(target) => format!("ssh-password:{target}"),
            Self::Passphrase(path) => format!("ssh-passphrase:{path}"),
        }
    }
}

/// Keeps secrets. Calls may block (the keychain can ask the user to unlock it).
/// Problems are never fatal: the user is just asked again.
pub trait SecretStore: Send + Sync {
    /// The saved secret, if there is one.
    fn get(&self, key: &SecretKey) -> Option<Secret>;
    /// Saves it; `false` if that wasn't possible.
    fn set(&self, key: &SecretKey, secret: &Secret) -> bool;
    /// Forgets it.
    fn remove(&self, key: &SecretKey);
}

/// The system keychain (Secret Service on Linux).
#[derive(Debug, Clone, Copy, Default)]
pub struct Keychain;

impl Keychain {
    fn entry(key: &SecretKey) -> keyring::Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, &key.entry())
    }
}

/// The kind of problem only: some keyring errors carry the stored bytes.
fn reason(error: &keyring::Error) -> &'static str {
    match error {
        keyring::Error::NoEntry => "no entry",
        keyring::Error::NoDefaultStore => "no keychain on this computer",
        keyring::Error::NoStorageAccess(_) => "the keychain is locked",
        _ => "keychain error",
    }
}

impl SecretStore for Keychain {
    fn get(&self, key: &SecretKey) -> Option<Secret> {
        match Self::entry(key).and_then(|entry| entry.get_password()) {
            Ok(text) => Some(Secret::new(text)),
            Err(error) => {
                tracing::debug!(reason = reason(&error), "no saved secret");
                None
            }
        }
    }

    fn set(&self, key: &SecretKey, secret: &Secret) -> bool {
        let saved = Self::entry(key).and_then(|entry| entry.set_password(secret.expose()));
        if let Err(error) = &saved {
            tracing::warn!(reason = reason(error), "couldn't save a secret");
        }
        saved.is_ok()
    }

    fn remove(&self, key: &SecretKey) {
        if let Err(error) = Self::entry(key).and_then(|entry| entry.delete_credential()) {
            tracing::debug!(reason = reason(&error), "no secret removed");
        }
    }
}
