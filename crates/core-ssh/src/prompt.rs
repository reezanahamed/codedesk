//! Questions to the user while connecting.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use zeroize::Zeroizing;

use crate::known_hosts::SavedKey;

/// A password or passphrase. Never printed, removed from memory after use.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret.
    #[must_use]
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }

    /// The secret itself. Only for the login and the keychain.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// What the app must ask before it can go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Question {
    /// First connection (screen 15). Yes = [`Answer::Yes`].
    TrustHost {
        /// The server's key.
        key: SavedKey,
    },
    /// The server's key is not the saved one (screen 22). [`Answer::Yes`] = the user
    /// confirmed twice that the saved key must be replaced.
    IdentityChanged {
        /// What we know.
        saved: Vec<SavedKey>,
        /// What the server shows now.
        now: SavedKey,
    },
    /// Passphrase of a key file (screen 16).
    Passphrase {
        /// The key file, as the user wrote it.
        path: String,
        /// The last one was wrong.
        again: bool,
    },
    /// Password of the user on the server.
    Password {
        /// The last one was wrong.
        again: bool,
    },
    /// May the helper be copied to the server (screen 17)? [`Answer::No`] = not now.
    InstallHelper {
        /// Size of the program.
        bytes: usize,
    },
    /// A question of the server itself, e.g. a one-time code. Untrusted text, cleaned.
    Server {
        /// The question.
        text: String,
        /// Whether the typed text may be shown.
        echo: bool,
    },
}

/// The user's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Cancel: the connection is given up.
    No,
    /// Trust, or replace the key.
    Yes,
    /// A typed text.
    Secret {
        /// The text.
        secret: Secret,
        /// Save it in the system keychain once it has worked.
        remember: bool,
    },
}

/// Future returned by [`Prompter::ask`].
pub type AnswerFuture<'a> = Pin<Box<dyn Future<Output = Answer> + Send + 'a>>;

/// Shows questions to the user.
pub trait Prompter: Send + Sync {
    /// Ask and wait for the answer.
    fn ask(&self, question: Question) -> AnswerFuture<'_>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_never_printed() {
        let answer = Answer::Secret {
            secret: Secret::new("hunter2".into()),
            remember: true,
        };
        assert!(!format!("{answer:?}").contains("hunter2"));
    }

    #[test]
    fn question_json() {
        assert_eq!(
            serde_json::to_value(Question::Passphrase {
                path: "~/.ssh/k".into(),
                again: false
            })
            .unwrap(),
            serde_json::json!({ "kind": "passphrase", "path": "~/.ssh/k", "again": false })
        );
    }
}
