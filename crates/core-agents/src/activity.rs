//! "Changed by claude": which agent worked in a folder when a file was written.
//!
//! Compares the file's change time with the times each agent was working in a
//! folder above it. That works for every file (the watcher only sees shown
//! folders) and needs no work per file event. It can't tell an agent's change
//! from your own one made at the same moment.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use core_common::SessionId;
use core_common::limits::{
    ATTRIBUTION_MAX_PERIODS, ATTRIBUTION_SLACK_AFTER_MS, ATTRIBUTION_SLACK_BEFORE_MS,
};

#[derive(Debug)]
struct Period {
    session: SessionId,
    agent: &'static str,
    root: PathBuf,
    /// Unix ms.
    from: u64,
    /// Unix ms; `None` = still working.
    to: Option<u64>,
}

/// When which agent was working where.
#[derive(Debug, Default)]
pub struct ActivityLog {
    periods: VecDeque<Period>,
}

impl ActivityLog {
    /// `agent` started working in `root`. Nothing changes if it already was; another
    /// agent in the same session ends the old one's period.
    pub fn started(&mut self, session: SessionId, agent: &'static str, root: &Path, now_ms: u64) {
        let open = self
            .periods
            .iter()
            .find(|p| p.session == session && p.to.is_none());
        match open {
            Some(period) if period.agent == agent => return,
            Some(_) => self.stopped(session, now_ms),
            None => {}
        }
        if self.periods.len() >= ATTRIBUTION_MAX_PERIODS {
            // The oldest finished period; an agent that still works keeps its own.
            let oldest = self.periods.iter().position(|p| p.to.is_some());
            self.periods.remove(oldest.unwrap_or(0));
        }
        self.periods.push_back(Period {
            session,
            agent,
            root: root.to_path_buf(),
            from: now_ms,
            to: None,
        });
    }

    /// The session's agent stopped working (or was not working).
    pub fn stopped(&mut self, session: SessionId, now_ms: u64) {
        for period in &mut self.periods {
            if period.session == session && period.to.is_none() {
                period.to = Some(now_ms);
            }
        }
    }

    /// Agents that worked in a folder above `path` at `modified_ms`. More than one
    /// = it can't be known which of them it was.
    #[must_use]
    pub fn changed_by(&self, path: &Path, modified_ms: u64) -> Vec<&'static str> {
        let mut agents = Vec::new();
        for period in &self.periods {
            let began = period.from.saturating_sub(ATTRIBUTION_SLACK_BEFORE_MS) <= modified_ms;
            let not_over = period
                .to
                .is_none_or(|to| modified_ms <= to.saturating_add(ATTRIBUTION_SLACK_AFTER_MS));
            if began
                && not_over
                && path.starts_with(&period.root)
                && !agents.contains(&period.agent)
            {
                agents.push(period.agent);
            }
        }
        agents
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_000_000;

    #[test]
    fn names_the_agent_that_worked_above_the_file() {
        let (a, b) = (SessionId::new(), SessionId::new());
        let shop = Path::new("/p/shop");
        let file = Path::new("/p/shop/src/a.ts");
        let mut log = ActivityLog::default();
        log.started(a, "claude", shop, T);
        assert_eq!(log.changed_by(file, T + 60_000), ["claude"]);
        assert!(log.changed_by(file, T - 5000).is_empty(), "before");
        assert!(log.changed_by(Path::new("/p/shop2/a"), T).is_empty());

        log.stopped(a, T + 10_000);
        assert_eq!(log.changed_by(file, T + 11_000), ["claude"], "last write");
        assert!(log.changed_by(file, T + 60_000).is_empty(), "after");

        log.started(b, "codex", Path::new("/p"), T + 9000);
        assert_eq!(log.changed_by(file, T + 9500), ["claude", "codex"]);
        assert_eq!(log.changed_by(file, T + 60_000), ["codex"]);
    }

    #[test]
    fn keeps_a_limited_history() {
        let mut log = ActivityLog::default();
        for i in 0..ATTRIBUTION_MAX_PERIODS as u64 + 5 {
            let session = SessionId::new();
            log.started(session, "claude", Path::new("/p"), T + i);
            log.stopped(session, T + i);
        }
        assert_eq!(log.periods.len(), ATTRIBUTION_MAX_PERIODS);
    }

    #[test]
    fn an_agent_that_still_works_keeps_its_period() {
        let working = SessionId::new();
        let mut log = ActivityLog::default();
        log.started(working, "claude", Path::new("/p/shop"), T);
        for i in 0..ATTRIBUTION_MAX_PERIODS as u64 {
            let session = SessionId::new();
            log.started(session, "codex", Path::new("/other"), T + i);
            log.stopped(session, T + i);
        }
        assert_eq!(log.changed_by(Path::new("/p/shop/a"), T + 1), ["claude"]);
    }

    #[test]
    fn another_agent_in_the_same_session_gets_its_own_period() {
        let session = SessionId::new();
        let shop = Path::new("/p/shop");
        let file = Path::new("/p/shop/a");
        let mut log = ActivityLog::default();
        log.started(session, "claude", shop, T);
        log.started(session, "claude", shop, T + 1000);
        log.started(session, "codex", shop, T + 60_000);
        assert_eq!(log.changed_by(file, T + 5000), ["claude"]);
        assert_eq!(log.changed_by(file, T + 120_000), ["codex"]);
    }
}
