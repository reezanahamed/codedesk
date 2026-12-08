//! Folder watcher. Watches only the folders the file panel shows (the root and
//! expanded folders), each **non-recursively** — so a project with a huge
//! `node_modules` or `target` costs nothing and inotify limits are never near.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::Instant;

use core_common::limits::{FS_WATCH_DEBOUNCE, FS_WATCH_MAX_DELAY, FS_WATCH_RETRY_INTERVAL};
use notify::event::{EventKind, ModifyKind};
use notify::{Config, Event, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};

use crate::batch::{ChangeBatcher, FsChange};
use crate::error::FsError;

/// Receives debounced changes (on the watch's own thread).
pub type ChangeCallback = Box<dyn FnMut(FsChange) + Send + 'static>;

/// A running watch. Dropping it stops watching.
pub trait DirWatch: Send {
    /// Watch exactly these folders (absolute paths), non-recursively. Folders
    /// not in the list stop being watched. Folders that don't exist are skipped
    /// until they appear in a watched folder. Newly watched folders are reported as
    /// changed: the caller may have listed them before the watch began.
    ///
    /// # Errors
    /// [`FsError::Watch`] if some folder couldn't be watched (e.g. the inotify
    /// limit). The other folders are still watched.
    fn set_dirs(&mut self, dirs: &[PathBuf]) -> Result<(), FsError>;
}

/// Watch on this computer (inotify on Linux).
pub struct LocalWatch {
    folders: Arc<Mutex<Folders>>,
}

/// What the watch's thread receives.
enum Message {
    /// From the OS watcher.
    Os(notify::Result<Event>),
    /// These folders are watched from now on (maybe none: the wanted ones changed).
    Added(Vec<PathBuf>),
}

/// The watched folders, shared with the watch's thread.
struct Folders {
    /// To the watch's thread. Dropped together with `watcher`: that ends the thread.
    messages: Sender<Message>,
    watcher: RecommendedWatcher,
    wanted: BTreeSet<PathBuf>,
    watched: BTreeSet<PathBuf>,
    /// The last failure that was reported, so each is reported once.
    reported: Option<String>,
}

impl std::fmt::Debug for LocalWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalWatch")
            .field("watched", &lock(&self.folders).watched.len())
            .finish_non_exhaustive()
    }
}

impl LocalWatch {
    /// Starts the OS watcher and the debounce thread.
    ///
    /// # Errors
    /// [`FsError::Watch`] when the OS watcher or the thread can't start.
    pub fn start(mut on_change: ChangeCallback) -> Result<Self, FsError> {
        let (sender, receiver) = mpsc::channel::<Message>();
        let os_events = sender.clone();
        // Only changes that matter for the tree or git marks. No access events:
        // `git status` reads files, and reporting that would loop forever.
        let config = Config::default().with_event_kinds(
            EventKindMask::CREATE
                | EventKindMask::REMOVE
                | EventKindMask::MODIFY_DATA
                | EventKindMask::MODIFY_NAME,
        );
        let watcher = RecommendedWatcher::new(
            move |event| {
                // Fails only when the thread is gone: the watch is over.
                let _ = os_events.send(Message::Os(event));
            },
            config,
        )
        .map_err(|error| FsError::Watch(error.to_string()))?;
        let folders = Arc::new(Mutex::new(Folders {
            messages: sender,
            watcher,
            wanted: BTreeSet::new(),
            watched: BTreeSet::new(),
            reported: None,
        }));
        // Weak: the thread must not keep a closed watch alive.
        let shared = Arc::downgrade(&folders);
        thread::Builder::new()
            .name("fs-watch".into())
            .spawn(move || {
                let mut batcher = ChangeBatcher::new(FS_WATCH_DEBOUNCE, FS_WATCH_MAX_DELAY);
                let mut touched = BTreeSet::new();
                // While a wanted folder isn't watched: when to try again.
                let mut retry_at: Option<Instant> = None;
                loop {
                    let wake = [batcher.deadline(), retry_at].into_iter().flatten().min();
                    let received = match wake {
                        Some(wake) => {
                            receiver.recv_timeout(wake.saturating_duration_since(Instant::now()))
                        }
                        None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    match received {
                        Ok(Message::Os(Ok(event))) => {
                            if lists_changed(&event) {
                                touched.extend(event.paths.iter().cloned());
                            }
                            add_event(&mut batcher, &event);
                        }
                        Ok(Message::Os(Err(error))) => {
                            tracing::debug!(%error, "file watch error");
                            let lost = FsChange {
                                rescan: true,
                                ..FsChange::default()
                            };
                            batcher.add(lost, Instant::now());
                        }
                        Ok(Message::Added(dirs)) => {
                            if !dirs.is_empty() {
                                batcher.add(added(dirs), Instant::now());
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        // The watcher was dropped: the watch is over.
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    if retry_at.is_some_and(|at| at <= Instant::now()) {
                        retry_at = None;
                        if let Some(change) = retry_missing(&shared) {
                            batcher.add(change, Instant::now());
                        }
                    }
                    if let Some(mut change) = batcher.take_due(Instant::now()) {
                        watch_again(&shared, &std::mem::take(&mut touched), &mut change);
                        on_change(change);
                    }
                    if retry_at.is_none() && has_missing(&shared) {
                        retry_at = Some(Instant::now() + FS_WATCH_RETRY_INTERVAL);
                    }
                }
            })
            .map_err(|error| FsError::Watch(error.to_string()))?;
        Ok(Self { folders })
    }
}

impl DirWatch for LocalWatch {
    fn set_dirs(&mut self, dirs: &[PathBuf]) -> Result<(), FsError> {
        let mut folders = lock(&self.folders);
        folders.wanted = dirs.iter().cloned().collect();
        let removed: Vec<PathBuf> = folders
            .watched
            .difference(&folders.wanted)
            .cloned()
            .collect();
        folders.unwatch(removed);
        let (added, failure) = folders.watch_missing();
        // Also when nothing was added: the thread then tries the missing ones again.
        // Fails only when the thread is gone: no more reports anyway.
        let _ = folders.messages.send(Message::Added(added));
        // The caller reports this one.
        folders.reported.clone_from(&failure);
        failure.map_or(Ok(()), |message| {
            tracing::warn!(error = message, "couldn't watch a folder");
            Err(FsError::Watch(message))
        })
    }
}

impl Folders {
    fn unwatch(&mut self, dirs: Vec<PathBuf>) {
        for dir in dirs {
            // The folder may be gone already (its watch went with it).
            if let Err(error) = self.watcher.unwatch(&dir) {
                tracing::debug!(%error, "unwatch failed");
            }
            self.watched.remove(&dir);
        }
    }

    /// Watches the wanted folders that aren't watched yet. Returns the new ones and
    /// the first failure (a folder that doesn't exist is not a failure).
    fn watch_missing(&mut self) -> (Vec<PathBuf>, Option<String>) {
        let mut added = Vec::new();
        let mut failure = None;
        let missing: Vec<PathBuf> = self.wanted.difference(&self.watched).cloned().collect();
        for dir in missing {
            match self.watcher.watch(&dir, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.watched.insert(dir.clone());
                    added.push(dir);
                }
                Err(error) if is_missing(&dir) => {
                    tracing::debug!(%error, "skipped a folder that no longer exists");
                }
                Err(error) => {
                    failure.get_or_insert(error.to_string());
                }
            }
        }
        (added, failure)
    }

    /// A failure not reported yet; none clears the last one.
    fn news(&mut self, failure: Option<String>) -> Option<String> {
        if failure == self.reported {
            return None;
        }
        self.reported.clone_from(&failure);
        failure
    }
}

/// Newly watched folders count as changed: files can be in them already.
fn added(dirs: Vec<PathBuf>) -> FsChange {
    FsChange {
        dirs: dirs.clone(),
        content_dirs: dirs,
        ..FsChange::default()
    }
}

/// Some wanted folder isn't watched (gone, or watching it failed).
fn has_missing(folders: &Weak<Mutex<Folders>>) -> bool {
    folders.upgrade().is_some_and(|folders| {
        let folders = lock(&folders);
        folders.wanted.difference(&folders.watched).next().is_some()
    })
}

/// Tries the missing folders again (one that came back, an inotify limit raised).
fn retry_missing(folders: &Weak<Mutex<Folders>>) -> Option<FsChange> {
    let folders = folders.upgrade()?;
    let mut folders = lock(&folders);
    let (dirs, failure) = folders.watch_missing();
    let change = FsChange {
        watch_error: folders.news(failure),
        ..added(dirs)
    };
    (change != FsChange::default()).then_some(change)
}

fn lock(folders: &Mutex<Folders>) -> MutexGuard<'_, Folders> {
    folders.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The OS watches a folder itself, not its path: a deleted, renamed or replaced
/// folder is no longer watched under its path. `touched`: created, removed and
/// renamed paths; after lost events (`rescan`) every folder may have been replaced.
/// Folders watched again count as changed (files can be in them already).
fn watch_again(folders: &Weak<Mutex<Folders>>, touched: &BTreeSet<PathBuf>, change: &mut FsChange) {
    let Some(folders) = folders.upgrade() else {
        return;
    };
    let mut folders = lock(&folders);
    let lost: Vec<PathBuf> = folders
        .watched
        .iter()
        .filter(|dir| change.rescan || dir.ancestors().any(|path| touched.contains(path)))
        .cloned()
        .collect();
    folders.unwatch(lost);
    let (added, failure) = folders.watch_missing();
    if let Some(error) = &failure {
        tracing::warn!(error, "couldn't watch a folder again");
    }
    if let Some(error) = folders.news(failure) {
        change.watch_error = Some(error);
    }
    for dirs in [&mut change.dirs, &mut change.content_dirs] {
        dirs.extend(added.iter().cloned());
        dirs.sort();
        dirs.dedup();
    }
}

fn is_missing(dir: &Path) -> bool {
    !dir.is_dir()
}

/// Something was created, removed or renamed.
fn lists_changed(event: &Event) -> bool {
    matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    )
}

/// Maps one OS event to changed folders: an entry created / removed / renamed
/// changes its parent's list; a content write only matters for git and the viewer.
fn add_event(batcher: &mut ChangeBatcher, event: &Event) {
    let parents: Vec<PathBuf> = event
        .paths
        .iter()
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect();
    let mut change = FsChange {
        rescan: event.need_rescan(),
        ..FsChange::default()
    };
    if lists_changed(event) {
        change.dirs = parents;
    } else {
        change.content_dirs = parents;
    }
    batcher.add(change, Instant::now());
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use notify::event::Flag;

    use super::*;

    /// Far above the debounce (100–400 ms) so slow machines pass.
    const WAIT: Duration = Duration::from_secs(5);
    /// No report for this long: everything before has been reported.
    const QUIET: Duration = Duration::from_millis(600);

    #[test]
    fn lost_events_renew_the_watches_of_replaced_folders() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let sub = root.join("above/sub");
        fs::create_dir_all(&sub).unwrap();
        let (sender, changes) = mpsc::channel();
        let mut watch = LocalWatch::start(Box::new(move |change| {
            let _ = sender.send(change);
        }))
        .unwrap();
        watch.set_dirs(std::slice::from_ref(&sub)).unwrap();

        // `above` isn't watched, so this sends no event: the same as a lost one.
        fs::rename(root.join("above"), root.join("old")).unwrap();
        fs::create_dir_all(&sub).unwrap();
        while changes.recv_timeout(QUIET).is_ok() {}

        // What notify sends when the OS queue overflows.
        let overflow = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        let messages = lock(&watch.folders).messages.clone();
        messages.send(Message::Os(Ok(overflow))).unwrap();
        assert!(changes.recv_timeout(WAIT).unwrap().rescan);
        while changes.recv_timeout(QUIET).is_ok() {}

        fs::write(sub.join("later.txt"), "x").unwrap();
        let change = changes.recv_timeout(WAIT).expect("no change reported");
        assert_eq!(change.dirs, [sub]);
    }
}
