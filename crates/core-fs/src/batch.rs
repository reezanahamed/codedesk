//! Collects changed folders and decides when to report them (debounce).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// One report from a watch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FsChange {
    /// Folders whose list of entries changed (something created, deleted or
    /// renamed in them). Absolute paths, sorted, no duplicates.
    pub dirs: Vec<PathBuf>,
    /// Folders with a file whose content was written. Enough to refresh git
    /// marks and the viewer, not the tree. Absolute paths, sorted, no duplicates.
    pub content_dirs: Vec<PathBuf>,
    /// The OS dropped events (queue overflow): refresh everything.
    pub rescan: bool,
    /// Watching some folder (again) failed, e.g. the inotify limit: it won't update
    /// by itself. Each new failure is reported once.
    pub watch_error: Option<String>,
}

/// Trailing-edge debounce with a maximum delay: reports after `quiet` without
/// new changes, but never later than `max_delay` after the first one.
#[derive(Debug)]
pub struct ChangeBatcher {
    quiet: Duration,
    max_delay: Duration,
    dirs: BTreeSet<PathBuf>,
    content_dirs: BTreeSet<PathBuf>,
    rescan: bool,
    watch_error: Option<String>,
    first_at: Option<Instant>,
    last_at: Option<Instant>,
}

impl ChangeBatcher {
    /// A batcher with the given timings.
    #[must_use]
    pub fn new(quiet: Duration, max_delay: Duration) -> Self {
        Self {
            quiet,
            max_delay,
            dirs: BTreeSet::new(),
            content_dirs: BTreeSet::new(),
            rescan: false,
            watch_error: None,
            first_at: None,
            last_at: None,
        }
    }

    /// Adds changes seen at `now`.
    pub fn add(&mut self, change: FsChange, now: Instant) {
        self.dirs.extend(change.dirs);
        self.content_dirs.extend(change.content_dirs);
        self.rescan |= change.rescan;
        if change.watch_error.is_some() {
            self.watch_error = change.watch_error;
        }
        self.first_at.get_or_insert(now);
        self.last_at = Some(now);
    }

    /// When the pending changes are due, or `None` if nothing is pending.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        let first = self.first_at?;
        let last = self.last_at?;
        Some((last + self.quiet).min(first + self.max_delay))
    }

    /// Takes the pending changes if they are due at `now`.
    pub fn take_due(&mut self, now: Instant) -> Option<FsChange> {
        if self.deadline()? > now {
            return None;
        }
        let change = FsChange {
            dirs: std::mem::take(&mut self.dirs).into_iter().collect(),
            content_dirs: std::mem::take(&mut self.content_dirs).into_iter().collect(),
            rescan: std::mem::take(&mut self.rescan),
            watch_error: self.watch_error.take(),
        };
        self.first_at = None;
        self.last_at = None;
        if change == FsChange::default() {
            None
        } else {
            Some(change)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Duration = Duration::from_millis(100);
    const MAX: Duration = Duration::from_millis(400);

    fn ms(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    fn dirs(paths: &[&str]) -> FsChange {
        FsChange {
            dirs: paths.iter().map(PathBuf::from).collect(),
            ..FsChange::default()
        }
    }

    #[test]
    fn a_watch_error_alone_is_reported() {
        let start = Instant::now();
        let mut batcher = ChangeBatcher::new(QUIET, MAX);
        let failed = FsChange {
            watch_error: Some("inotify limit".into()),
            ..FsChange::default()
        };
        batcher.add(failed.clone(), start);
        assert_eq!(batcher.take_due(ms(start, 100)), Some(failed));
        assert_eq!(batcher.take_due(ms(start, 1000)), None);
    }

    #[test]
    fn reports_after_quiet_time_with_merged_dirs() {
        let start = Instant::now();
        let mut batcher = ChangeBatcher::new(QUIET, MAX);
        assert_eq!(batcher.deadline(), None);
        batcher.add(dirs(&["/r/b"]), start);
        let written = FsChange {
            content_dirs: vec![PathBuf::from("/r/c")],
            ..dirs(&["/r/a", "/r/b"])
        };
        batcher.add(written, ms(start, 50));
        assert_eq!(batcher.take_due(ms(start, 120)), None);
        let change = batcher.take_due(ms(start, 150)).unwrap();
        assert_eq!(change.dirs, [PathBuf::from("/r/a"), PathBuf::from("/r/b")]);
        assert_eq!(change.content_dirs, [PathBuf::from("/r/c")]);
        assert!(!change.rescan);
        assert_eq!(batcher.deadline(), None);
    }

    #[test]
    fn long_bursts_still_report_at_max_delay() {
        let start = Instant::now();
        let mut batcher = ChangeBatcher::new(QUIET, MAX);
        for step in 0..10 {
            batcher.add(dirs(&["/r"]), ms(start, step * 50));
        }
        assert_eq!(batcher.deadline(), Some(ms(start, 400)));
        assert!(batcher.take_due(ms(start, 400)).is_some());
    }

    #[test]
    fn empty_batch_reports_nothing() {
        let start = Instant::now();
        let mut batcher = ChangeBatcher::new(QUIET, MAX);
        batcher.add(FsChange::default(), start);
        assert_eq!(batcher.take_due(ms(start, 500)), None);
    }
}
