//! A watch for file systems without change events (servers over SFTP,
//! decision #195): it lists the watched folders again and again and compares.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use core_common::limits::{
    FS_POLL_BUSY_FACTOR, FS_POLL_IDLE_AFTER, FS_POLL_IDLE_INTERVAL, FS_POLL_INTERVAL,
};

use crate::batch::FsChange;
use crate::entry::EntryKind;
use crate::error::FsError;
use crate::watch::{ChangeCallback, DirWatch};

/// What polling compares for one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryStamp {
    /// The entry itself (a symlink is `Other`: it isn't followed here).
    pub kind: EntryKind,
    /// Size in bytes.
    pub size: u64,
    /// Last change, Unix time in ms.
    pub modified_ms: u64,
}

/// A folder's entries by name, as one polling round saw them.
pub type DirSnapshot = BTreeMap<String, EntryStamp>;

/// Lists folders for a [`PollWatch`]. Runs on the watch's own thread.
pub trait DirScanner: Send + Sync + 'static {
    /// Snapshots of `dirs`, in the same order. A folder that doesn't exist is
    /// [`FsError::NotFound`]; any other error means "couldn't look this time".
    fn scan(&self, dirs: &[PathBuf]) -> Vec<Result<DirSnapshot, FsError>>;
}

/// How often to poll (constants from `limits`; tests use shorter ones).
#[derive(Debug, Clone, Copy)]
pub struct PollTiming {
    /// Normal time between rounds.
    pub interval: Duration,
    /// Time between rounds once nothing changed for `idle_after`.
    pub idle_interval: Duration,
    /// See `idle_interval`.
    pub idle_after: Duration,
    /// Wait at least this many times as long as the last round took.
    pub busy_factor: u32,
}

impl Default for PollTiming {
    fn default() -> Self {
        Self {
            interval: FS_POLL_INTERVAL,
            idle_interval: FS_POLL_IDLE_INTERVAL,
            idle_after: FS_POLL_IDLE_AFTER,
            busy_factor: FS_POLL_BUSY_FACTOR,
        }
    }
}

impl PollTiming {
    /// Time until the next round, from the time since the last change and how
    /// long the last round took.
    #[must_use]
    pub fn next_wait(&self, since_change: Duration, round: Duration) -> Duration {
        let base = if since_change < self.idle_after {
            self.interval
        } else {
            self.idle_interval
        };
        base.max(round.saturating_mul(self.busy_factor))
    }
}

/// A running polling watch. Dropping it ends its thread after the current round.
#[derive(Debug)]
pub struct PollWatch {
    wanted: Sender<Vec<PathBuf>>,
}

impl PollWatch {
    /// Starts polling with `scanner`; nothing is watched until `set_dirs`.
    ///
    /// # Errors
    /// [`FsError::Watch`] when the thread can't start.
    pub fn start(
        scanner: Box<dyn DirScanner>,
        timing: PollTiming,
        on_change: ChangeCallback,
    ) -> Result<Self, FsError> {
        let (wanted, receiver) = mpsc::channel();
        let mut poller = Poller {
            scanner,
            on_change,
            seen: HashMap::new(),
            last_change: Instant::now(),
        };
        thread::Builder::new()
            .name("fs-poll".into())
            .spawn(move || {
                let mut next_round = Instant::now() + timing.interval;
                loop {
                    let wait = next_round.saturating_duration_since(Instant::now());
                    match receiver.recv_timeout(wait) {
                        Ok(dirs) => poller.set_dirs(dirs),
                        Err(RecvTimeoutError::Timeout) => {
                            let started = Instant::now();
                            poller.round();
                            let since_change = poller.last_change.elapsed();
                            next_round =
                                Instant::now() + timing.next_wait(since_change, started.elapsed());
                        }
                        // The watch was dropped.
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            })
            .map_err(|error| FsError::Watch(error.to_string()))?;
        Ok(Self { wanted })
    }
}

impl DirWatch for PollWatch {
    fn set_dirs(&mut self, dirs: &[PathBuf]) -> Result<(), FsError> {
        // Fails only when the thread is gone: no more reports anyway.
        let _ = self.wanted.send(dirs.to_vec());
        Ok(())
    }
}

/// The watch's thread.
struct Poller {
    scanner: Box<dyn DirScanner>,
    on_change: ChangeCallback,
    /// Watched folders; `None` = doesn't exist (or wasn't seen yet).
    seen: HashMap<PathBuf, Option<DirSnapshot>>,
    last_change: Instant,
}

impl Poller {
    /// New folders are listed first, then reported: the caller may have listed
    /// them before, and every change after this listing is found by later rounds.
    fn set_dirs(&mut self, dirs: Vec<PathBuf>) {
        let wanted: BTreeSet<PathBuf> = dirs.into_iter().collect();
        self.seen.retain(|dir, _| wanted.contains(dir));
        let added: Vec<PathBuf> = wanted
            .into_iter()
            .filter(|dir| !self.seen.contains_key(dir))
            .collect();
        let mut found = Vec::new();
        for (dir, result) in added.iter().zip(self.scanner.scan(&added)) {
            let snapshot = result.ok();
            if snapshot.is_some() {
                found.push(dir.clone());
            }
            self.seen.insert(dir.clone(), snapshot);
        }
        if !found.is_empty() {
            self.report(FsChange {
                dirs: found.clone(),
                content_dirs: found,
                ..FsChange::default()
            });
        }
    }

    fn round(&mut self) {
        let dirs: Vec<PathBuf> = self.seen.keys().cloned().collect();
        let mut change = FsChange::default();
        for (dir, result) in dirs.iter().zip(self.scanner.scan(&dirs)) {
            let now = match result {
                Ok(snapshot) => Some(snapshot),
                Err(FsError::NotFound) => None,
                Err(error) => {
                    // Couldn't look (connection down): keep the old picture.
                    tracing::debug!(%error, "a polling round failed");
                    continue;
                }
            };
            let Some(before) = self.seen.get_mut(dir) else {
                continue;
            };
            let (listed, content) = compare(before.as_ref(), now.as_ref());
            if listed {
                change.dirs.push(dir.clone());
            }
            if content {
                change.content_dirs.push(dir.clone());
            }
            *before = now;
        }
        if !change.dirs.is_empty() || !change.content_dirs.is_empty() {
            self.report(change);
        }
    }

    fn report(&mut self, mut change: FsChange) {
        change.dirs.sort();
        change.content_dirs.sort();
        self.last_change = Instant::now();
        (self.on_change)(change);
    }
}

/// (the list of entries changed, a file's content changed). A folder that
/// appears counts as both, one that vanishes as a list change.
fn compare(before: Option<&DirSnapshot>, now: Option<&DirSnapshot>) -> (bool, bool) {
    match (before, now) {
        (None, None) => (false, false),
        (None, Some(_)) => (true, true),
        (Some(_), None) => (true, false),
        (Some(before), Some(now)) => {
            let same_names = before.len() == now.len()
                && before
                    .iter()
                    .zip(now)
                    .all(|((a, a_stamp), (b, b_stamp))| a == b && a_stamp.kind == b_stamp.kind);
            let content = before.iter().any(|(name, stamp)| {
                now.get(name).is_some_and(|other| {
                    other.kind == stamp.kind
                        && (other.size, other.modified_ms) != (stamp.size, stamp.modified_ms)
                })
            });
            (!same_names, content)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn stamp(kind: EntryKind, size: u64, modified_ms: u64) -> EntryStamp {
        EntryStamp {
            kind,
            size,
            modified_ms,
        }
    }

    fn snapshot(entries: &[(&str, EntryStamp)]) -> DirSnapshot {
        entries
            .iter()
            .map(|(name, stamp)| ((*name).to_owned(), *stamp))
            .collect()
    }

    #[test]
    fn compare_tells_list_and_content_changes_apart() {
        let file = stamp(EntryKind::File, 1, 1000);
        let a = snapshot(&[("a", file)]);
        assert_eq!(compare(Some(&a), Some(&a)), (false, false));
        let written = snapshot(&[("a", stamp(EntryKind::File, 1, 2000))]);
        assert_eq!(compare(Some(&a), Some(&written)), (false, true));
        let grown = snapshot(&[("a", stamp(EntryKind::File, 2, 1000))]);
        assert_eq!(compare(Some(&a), Some(&grown)), (false, true));
        let added = snapshot(&[("a", file), ("b", file)]);
        assert_eq!(compare(Some(&a), Some(&added)), (true, false));
        let renamed = snapshot(&[("b", file)]);
        assert_eq!(compare(Some(&a), Some(&renamed)), (true, false));
        let now_a_folder = snapshot(&[("a", stamp(EntryKind::Dir, 0, 1000))]);
        assert_eq!(compare(Some(&a), Some(&now_a_folder)), (true, false));
        assert_eq!(compare(None, Some(&a)), (true, true));
        assert_eq!(compare(Some(&a), None), (true, false));
        assert_eq!(compare(None, None), (false, false));
    }

    #[test]
    fn polling_slows_down_when_quiet_and_when_rounds_are_slow() {
        let timing = PollTiming::default();
        let quick = Duration::from_millis(10);
        assert_eq!(timing.next_wait(Duration::ZERO, quick), FS_POLL_INTERVAL);
        assert_eq!(
            timing.next_wait(FS_POLL_IDLE_AFTER, quick),
            FS_POLL_IDLE_INTERVAL
        );
        let slow = Duration::from_secs(3);
        assert_eq!(
            timing.next_wait(Duration::ZERO, slow),
            slow * FS_POLL_BUSY_FACTOR
        );
    }

    /// Folders in memory; `None` = can't be reached.
    #[derive(Clone, Default)]
    struct FakeServer(Arc<Mutex<Option<HashMap<PathBuf, DirSnapshot>>>>);

    impl FakeServer {
        fn set(&self, dir: &str, entries: &[(&str, EntryStamp)]) {
            let mut server = self.0.lock().unwrap();
            let dirs = server.get_or_insert_with(HashMap::new);
            dirs.insert(PathBuf::from(dir), snapshot(entries));
        }
        fn remove(&self, dir: &str) {
            if let Some(dirs) = self.0.lock().unwrap().as_mut() {
                dirs.remove(&PathBuf::from(dir));
            }
        }
        fn unreachable(&self) -> Option<HashMap<PathBuf, DirSnapshot>> {
            self.0.lock().unwrap().take()
        }
        fn back(&self, dirs: Option<HashMap<PathBuf, DirSnapshot>>) {
            *self.0.lock().unwrap() = dirs;
        }
    }

    impl DirScanner for FakeServer {
        fn scan(&self, dirs: &[PathBuf]) -> Vec<Result<DirSnapshot, FsError>> {
            let server = self.0.lock().unwrap();
            dirs.iter()
                .map(|dir| match server.as_ref() {
                    None => Err(FsError::Io(std::io::Error::other("offline"))),
                    Some(dirs) => dirs.get(dir).cloned().ok_or(FsError::NotFound),
                })
                .collect()
        }
    }

    const WAIT: Duration = Duration::from_secs(5);
    const QUIET: Duration = Duration::from_millis(150);

    fn paths(dirs: &[&str]) -> Vec<PathBuf> {
        dirs.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn changes_on_the_server_are_found() {
        let server = FakeServer::default();
        let file = stamp(EntryKind::File, 1, 1000);
        server.set("/r", &[("a", file)]);
        server.set("/r/src", &[]);
        let (sender, changes) = mpsc::channel();
        let timing = PollTiming {
            interval: Duration::from_millis(20),
            ..PollTiming::default()
        };
        let mut watch = PollWatch::start(
            Box::new(server.clone()),
            timing,
            Box::new(move |change| {
                let _ = sender.send(change);
            }),
        )
        .unwrap();
        let next = || changes.recv_timeout(WAIT).expect("no change reported");

        // Newly watched folders are reported (a missing one isn't, until it appears).
        watch.set_dirs(&paths(&["/r", "/r/new"])).unwrap();
        assert_eq!(next().dirs, paths(&["/r"]));
        watch.set_dirs(&paths(&["/r", "/r/new", "/r/src"])).unwrap();
        let added = next();
        assert_eq!(
            (added.dirs, added.content_dirs),
            (paths(&["/r/src"]), paths(&["/r/src"]))
        );

        server.set("/r", &[("a", stamp(EntryKind::File, 1, 2000))]);
        let written = next();
        assert_eq!(
            (written.dirs, written.content_dirs),
            (vec![], paths(&["/r"]))
        );

        server.set("/r/new", &[]);
        assert_eq!(next().dirs, paths(&["/r/new"]));
        server.remove("/r/src");
        assert_eq!(next().dirs, paths(&["/r/src"]));

        // Offline: nothing reported; back: what changed meanwhile.
        let dirs = server.unreachable();
        assert!(changes.recv_timeout(QUIET).is_err());
        server.back(dirs);
        server.set("/r", &[("a", stamp(EntryKind::File, 1, 2000)), ("b", file)]);
        assert_eq!(next().dirs, paths(&["/r"]));

        // A folder no longer watched isn't reported.
        watch.set_dirs(&paths(&["/r"])).unwrap();
        server.set("/r/new", &[("x", file)]);
        assert!(changes.recv_timeout(QUIET).is_err());
    }
}
