//! `ForegroundMonitor`: a background thread that checks which program runs in
//! each session and reports changes (tab labels: `bash` → `claude` → `bash`).
//!
//! Polling, because Linux sends no event when a terminal's foreground process
//! group changes. One check is a `tcgetpgrp` call and two small `/proc` reads
//! per session, so a short interval costs next to nothing.

use std::collections::HashMap;
use std::time::Duration;

use core_common::{SessionId, Ticker};

use crate::error::PtyError;
use crate::foreground::ForegroundProcess;
use crate::manager::SessionManager;

/// Called with a session and its new foreground program (`None` = unknown).
pub type ForegroundSink = Box<dyn Fn(SessionId, Option<ForegroundProcess>) + Send>;

/// Runs until [`ForegroundMonitor::stop`] is called or it is dropped.
#[derive(Debug)]
pub struct ForegroundMonitor(Ticker);

impl ForegroundMonitor {
    /// Check all sessions of `manager` every `interval`; call `on_change` for a
    /// new session and whenever a session's program changes.
    pub fn start(
        manager: SessionManager,
        interval: Duration,
        on_change: ForegroundSink,
    ) -> Result<Self, PtyError> {
        let mut known = HashMap::new();
        let ticker = Ticker::start("pty-foreground", interval, move || {
            for (id, process) in changes(&mut known, manager.foreground_all()) {
                on_change(id, process);
            }
        })
        .map_err(|e| PtyError::Spawn(e.to_string()))?;
        Ok(Self(ticker))
    }

    /// Stop the thread and wait for it to end.
    pub fn stop(&mut self) {
        self.0.stop();
    }
}

/// What a label cares about: the name and whether it is the shell. A new pid
/// for the same program (`ls`, then `ls` again) is not a change.
fn same(a: Option<&ForegroundProcess>, b: Option<&ForegroundProcess>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.name == b.name && a.is_shell == b.is_shell,
        (None, None) => true,
        _ => false,
    }
}

/// Update `known` with the `current` state and return what changed. Sessions
/// that ended are forgotten (their exit is reported elsewhere).
fn changes(
    known: &mut HashMap<SessionId, Option<ForegroundProcess>>,
    current: Vec<(SessionId, Option<ForegroundProcess>)>,
) -> Vec<(SessionId, Option<ForegroundProcess>)> {
    let mut changed = Vec::new();
    let mut next = HashMap::with_capacity(current.len());
    for (id, process) in current {
        let unchanged = known
            .get(&id)
            .is_some_and(|old| same(old.as_ref(), process.as_ref()));
        if !unchanged {
            changed.push((id, process.clone()));
        }
        next.insert(id, process);
    }
    *known = next;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, is_shell: bool) -> Option<ForegroundProcess> {
        Some(ForegroundProcess {
            pid: Some(pid),
            name: name.to_owned(),
            is_shell,
        })
    }

    #[test]
    fn reports_new_sessions_and_real_changes_only() {
        let mut known = HashMap::new();
        let a = SessionId::new();
        let b = SessionId::new();

        let first = changes(&mut known, vec![(a, process(1, "bash", true))]);
        assert_eq!(first, vec![(a, process(1, "bash", true))]);

        // Same program again → nothing; a second session → reported.
        let second = changes(
            &mut known,
            vec![(a, process(1, "bash", true)), (b, process(2, "zsh", true))],
        );
        assert_eq!(second, vec![(b, process(2, "zsh", true))]);

        // Program starts; another pid of the same program is no change.
        let third = changes(
            &mut known,
            vec![(a, process(5, "vim", false)), (b, process(2, "zsh", true))],
        );
        assert_eq!(third, vec![(a, process(5, "vim", false))]);
        let fourth = changes(
            &mut known,
            vec![(a, process(6, "vim", false)), (b, process(2, "zsh", true))],
        );
        assert!(fourth.is_empty());

        // Unknown is a change too; ended sessions are forgotten.
        let fifth = changes(&mut known, vec![(a, None)]);
        assert_eq!(fifth, vec![(a, None)]);
        assert!(!known.contains_key(&b));
    }
}
