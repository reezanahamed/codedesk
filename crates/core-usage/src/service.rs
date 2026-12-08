//! `UsageService`: the limits of all agents, reported on change.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::claude_bridge::ClaudeBridge;
use crate::codex::CodexUsage;
use crate::error::UsageError;
use crate::model::AgentUsage;

/// Receives the limits of all agents. Called with a lock held: must be quick and
/// must not call the service.
pub type UsageSink = Box<dyn Fn(&[AgentUsage]) + Send + Sync>;

/// Claude and Codex limits. Every method reads files: call it off the UI thread.
pub struct UsageService {
    claude: ClaudeBridge,
    codex: CodexUsage,
    /// Settings → Agents → Codex usage: off = its files aren't read.
    codex_enabled: AtomicBool,
    /// Last limits given to the sink.
    sent: Mutex<Vec<AgentUsage>>,
    sink: UsageSink,
}

impl std::fmt::Debug for UsageService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsageService")
            .field("claude", &self.claude)
            .field("codex", &self.codex)
            .finish_non_exhaustive()
    }
}

impl UsageService {
    /// `sink` gets the limits whenever [`UsageService::poll`] finds a change.
    #[must_use]
    pub fn new(claude: ClaudeBridge, codex: CodexUsage, sink: UsageSink) -> Self {
        Self {
            claude,
            codex,
            codex_enabled: AtomicBool::new(true),
            sent: Mutex::default(),
            sink,
        }
    }

    /// Updates the Claude helper to this app version (call once at start).
    pub fn refresh_bridge(&self) {
        if let Err(error) = self.claude.refresh() {
            tracing::warn!(%error, "couldn't update the Claude status line helper");
        }
    }

    /// The limits now, in panel order (Codex only while it is turned on).
    #[must_use]
    pub fn get(&self) -> Vec<AgentUsage> {
        let mut usage = vec![self.claude.usage()];
        if self.codex_enabled.load(Ordering::Relaxed) {
            usage.push(self.codex.usage());
        }
        usage
    }

    /// Turns reading Codex's usage files on or off (takes effect at the next poll).
    pub fn set_codex_enabled(&self, enabled: bool) {
        self.codex_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Look for changes; the sink is only called when there are some.
    pub fn poll(&self) {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let now = self.get();
        if *sent != now {
            (self.sink)(&now);
            *sent = now;
        }
    }

    /// Adds the helper to Claude's status line. Ask the user first!
    ///
    /// # Errors
    /// See [`ClaudeBridge::connect`].
    pub fn connect_claude(&self) -> Result<(), UsageError> {
        self.claude.connect()
    }

    /// Puts Claude's status line back as it was.
    ///
    /// # Errors
    /// See [`ClaudeBridge::disconnect`].
    pub fn disconnect_claude(&self) -> Result<(), UsageError> {
        self.claude.disconnect()
    }
}
