//! Reads what `statusline.sh` saved about the claude in each terminal (one file
//! per terminal, named after its [`SessionId`]).

use std::fs;
use std::path::{Path, PathBuf};

use core_common::SessionId;
use core_common::limits::USAGE_CLAUDE_MAX_BYTES;
use serde::Deserialize;

use crate::session_info::{SessionDetails, clean_name};

/// One saved line.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SavedSession {
    /// Claude's own session id.
    pub session: String,
    /// Name to show, e.g. `Opus 5.5`.
    pub model: Option<String>,
    /// Name for the command line, e.g. `claude-opus-5-5`.
    pub model_id: Option<String>,
    /// Missing for models without effort.
    pub effort: Option<String>,
    used_percent: Option<f64>,
    used_tokens: Option<u64>,
    window_tokens: Option<u64>,
}

impl SavedSession {
    fn details(self) -> SessionDetails {
        // 0 tokens = no reply yet, or none since /compact: nothing is known.
        let used_tokens = self.used_tokens.filter(|tokens| *tokens > 0);
        SessionDetails {
            model: clean_name(self.model),
            effort: clean_name(self.effort),
            used_percent: self.used_percent.filter(|_| used_tokens.is_some()),
            used_tokens,
            window_tokens: self.window_tokens,
        }
    }
}

/// The folder with the saved sessions.
#[derive(Debug)]
pub struct ClaudeSessions {
    dir: PathBuf,
}

impl ClaudeSessions {
    /// `dir` only exists when the user agreed.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Model, effort and context of the claude in a terminal.
    #[must_use]
    pub fn details(&self, terminal: SessionId) -> Option<SessionDetails> {
        self.session(terminal).map(SavedSession::details)
    }

    /// What was saved for a terminal.
    #[must_use]
    pub fn session(&self, terminal: SessionId) -> Option<SavedSession> {
        read_small(&self.file(terminal)).and_then(|text| serde_json::from_str(&text).ok())
    }

    /// Claude has ended in this terminal.
    pub fn forget(&self, terminal: SessionId) {
        let _ = fs::remove_file(self.file(terminal));
    }

    fn file(&self, terminal: SessionId) -> PathBuf {
        self.dir.join(terminal.to_string())
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() <= USAGE_CLAUDE_MAX_BYTES)
        .then(|| fs::read_to_string(path).ok())?
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn reads_and_forgets_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = ClaudeSessions::new(dir.path().to_path_buf());
        let terminal = SessionId::new();
        assert_eq!(sessions.details(terminal), None);

        let save = |text: &str| fs::write(dir.path().join(terminal.to_string()), text).unwrap();
        save(
            r#"{"session":"a-1","model":"Opus\u001b 5.5","model_id":"claude-opus-5-5","effort":"high","used_percent":10,"used_tokens":98900,"window_tokens":1000000}"#,
        );
        assert_eq!(
            sessions.details(terminal).unwrap(),
            SessionDetails {
                model: Some("Opus 5.5".into()),
                effort: Some("high".into()),
                used_percent: Some(10.0),
                used_tokens: Some(98_900),
                window_tokens: Some(1_000_000),
            }
        );
        assert_eq!(sessions.details(SessionId::new()), None);

        save("half a li");
        assert_eq!(sessions.details(terminal), None);
        sessions.forget(terminal);
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn no_reply_yet_means_unknown_not_zero() {
        let saved: SavedSession = serde_json::from_str(
            r#"{"session":"a","model":"Haiku","model_id":null,"effort":null,"used_percent":0,"used_tokens":0,"window_tokens":200000}"#,
        )
        .unwrap();
        let details = saved.details();
        assert_eq!((details.used_percent, details.used_tokens), (None, None));
        assert_eq!(
            (details.effort, details.window_tokens),
            (None, Some(200_000))
        );
    }
}
