//! Recent folders and the last folder (workflow 01: the next start reopens the
//! last folder, decision #30). Both live in the [`StateStore`].

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use core_common::limits::{FOLDER_CHECK_TIMEOUT, RECENT_FOLDERS_MAX};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ConfigError;
use crate::store::{StateStore, list_or_empty};

/// State key of the recent folders list (newest first).
pub const RECENT_FOLDERS_KEY: &str = "recent_folders";
/// State key of the folder the user worked in last.
pub const LAST_FOLDER_KEY: &str = "last_folder";

/// One entry of the recent folders list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFolder {
    /// Absolute, canonical path.
    pub path: String,
    /// When a tab was last opened in it (Unix time, milliseconds).
    pub opened_at: u64,
}

/// Put `entry` first, drop an older entry with the same path, keep at most `max`.
#[must_use]
pub fn push_recent(list: Vec<RecentFolder>, entry: RecentFolder, max: usize) -> Vec<RecentFolder> {
    let mut result = Vec::with_capacity(max);
    let rest: Vec<_> = list
        .into_iter()
        .filter(|item| item.path != entry.path)
        .collect();
    result.push(entry);
    result.extend(rest);
    result.truncate(max);
    result
}

/// The canonical form of `path` if it is an existing folder with a UTF-8 path
/// (the UI and the state file use strings).
pub fn canonical_folder(path: &Path) -> Result<String, ConfigError> {
    if !path.is_absolute() {
        return Err(ConfigError::NotAFolder);
    }
    let canonical: PathBuf = path.canonicalize().map_err(|_| ConfigError::NotAFolder)?;
    if !canonical.is_dir() {
        return Err(ConfigError::NotAFolder);
    }
    canonical
        .into_os_string()
        .into_string()
        .map_err(|_| ConfigError::NotAFolder)
}

/// Which of these paths `check` says yes to within `timeout`, in the same order.
/// Every path has its own thread: a dead network drive can block one forever.
fn answers_in_time(
    paths: &[String],
    timeout: Duration,
    check: impl Fn(&Path) -> bool + Copy + Send + 'static,
) -> Vec<bool> {
    let (sender, answers) = mpsc::channel();
    for (index, path) in paths.iter().enumerate() {
        let (sender, path) = (sender.clone(), PathBuf::from(path));
        let started = thread::Builder::new()
            .name("folder-check".into())
            .spawn(move || {
                // Nobody listens any more after the timeout.
                let _ = sender.send((index, check(&path)));
            });
        if let Err(error) = started {
            tracing::warn!(%error, "couldn't check a folder");
        }
    }
    drop(sender);
    let deadline = Instant::now() + timeout;
    let mut result = vec![false; paths.len()];
    while let Ok((index, exists)) =
        answers.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        result[index] = exists;
    }
    result
}

fn existing(paths: &[String]) -> Vec<bool> {
    answers_in_time(paths, FOLDER_CHECK_TIMEOUT, Path::is_dir)
}

/// The stored list. A list that was edited into something invalid is ignored (and
/// replaced on the next `open`) instead of failing.
fn parse_recent(value: Option<&Value>) -> Vec<RecentFolder> {
    list_or_empty(value, "recent folders")
}

/// Recent folders and the last folder, on top of a [`StateStore`].
#[derive(Debug, Clone, Copy)]
pub struct FolderHistory<'a> {
    store: &'a StateStore,
}

impl<'a> FolderHistory<'a> {
    /// Folder history kept in `store`.
    #[must_use]
    pub fn new(store: &'a StateStore) -> Self {
        Self { store }
    }

    /// Recent folders that still exist, newest first. Missing folders stay
    /// stored (an unplugged drive may come back) but are not shown. Blocking.
    pub fn recent(&self) -> Result<Vec<RecentFolder>, ConfigError> {
        let list = parse_recent(self.store.get(RECENT_FOLDERS_KEY)?.as_ref());
        let paths: Vec<String> = list.iter().map(|item| item.path.clone()).collect();
        let shown = list.into_iter().zip(existing(&paths));
        Ok(shown
            .filter_map(|(item, exists)| exists.then_some(item))
            .collect())
    }

    /// A tab was opened in `path`: it becomes the newest recent folder and the
    /// last folder. Returns its canonical path and the new list.
    pub fn open(
        &self,
        path: &Path,
        now_ms: u64,
    ) -> Result<(String, Vec<RecentFolder>), ConfigError> {
        let canonical = canonical_folder(path)?;
        let entry = RecentFolder {
            path: canonical.clone(),
            opened_at: now_ms,
        };
        self.store.update(RECENT_FOLDERS_KEY, |stored| {
            let list = push_recent(parse_recent(stored), entry, RECENT_FOLDERS_MAX);
            Ok(serde_json::to_value(list)?)
        })?;
        self.store
            .set(LAST_FOLDER_KEY, Value::String(canonical.clone()))?;
        Ok((canonical, self.recent()?))
    }

    /// The last folder, if it still exists.
    pub fn last(&self) -> Result<Option<String>, ConfigError> {
        Ok(match self.store.get(LAST_FOLDER_KEY)? {
            Some(Value::String(path)) if existing(std::slice::from_ref(&path)) == [true] => {
                Some(path)
            }
            _ => None,
        })
    }

    /// Remember `path` as the last folder (the user switched to a tab in it).
    pub fn set_last(&self, path: &Path) -> Result<(), ConfigError> {
        let canonical = canonical_folder(path)?;
        if self
            .store
            .get(LAST_FOLDER_KEY)?
            .as_ref()
            .and_then(Value::as_str)
            == Some(&canonical)
        {
            return Ok(()); // Unchanged: don't rewrite the file.
        }
        self.store.set(LAST_FOLDER_KEY, Value::String(canonical))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn entry(path: &str, opened_at: u64) -> RecentFolder {
        RecentFolder {
            path: path.to_owned(),
            opened_at,
        }
    }

    #[test]
    fn push_puts_newest_first_dedupes_and_caps() {
        let list = vec![entry("/a", 1), entry("/b", 2), entry("/c", 3)];
        let list = push_recent(list, entry("/b", 9), 10);
        assert_eq!(list, vec![entry("/b", 9), entry("/a", 1), entry("/c", 3)]);
        let list = push_recent(list, entry("/d", 10), 3);
        assert_eq!(list, vec![entry("/d", 10), entry("/b", 9), entry("/a", 1)]);
    }

    #[test]
    fn canonical_folder_rejects_relative_missing_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(canonical_folder(Path::new("relative")).is_err());
        assert!(canonical_folder(&dir.path().join("missing")).is_err());
        assert!(canonical_folder(&file).is_err());
        let canonical = canonical_folder(&dir.path().join(".")).unwrap();
        assert_eq!(Path::new(&canonical), dir.path().canonicalize().unwrap());
    }

    #[test]
    fn open_updates_recent_and_last_and_survives_reopen() {
        let config = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let store = StateStore::open(config.path()).unwrap();
        let history = FolderHistory::new(&store);
        assert!(history.recent().unwrap().is_empty());
        assert_eq!(history.last().unwrap(), None);

        history.open(a.path(), 1).unwrap();
        let (b_path, list) = history.open(b.path(), 2).unwrap();
        let (a_path, list2) = history.open(a.path(), 3).unwrap();
        assert_eq!(list.first().unwrap().path, b_path);
        assert_eq!(
            list2.iter().map(|e| &e.path).collect::<Vec<_>>(),
            vec![&a_path, &b_path]
        );
        assert_eq!(history.last().unwrap(), Some(a_path.clone()));

        history.set_last(b.path()).unwrap();
        let reopened = StateStore::open(config.path()).unwrap();
        let history = FolderHistory::new(&reopened);
        assert_eq!(history.last().unwrap(), Some(b_path));
        assert_eq!(history.recent().unwrap().len(), 2);
    }

    #[test]
    fn a_folder_that_does_not_answer_counts_as_missing() {
        let paths = ["/dead", "/ok", "/gone"].map(str::to_owned);
        let started = Instant::now();
        let answers = answers_in_time(&paths, Duration::from_millis(300), |path| {
            if path == Path::new("/dead") {
                thread::sleep(Duration::from_secs(5));
            }
            path != Path::new("/gone")
        });
        assert_eq!(answers, [false, true, false]);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn folders_opened_at_the_same_time_are_all_kept() {
        let config = tempfile::tempdir().unwrap();
        let folders: Vec<_> = (0..8).map(|_| tempfile::tempdir().unwrap()).collect();
        let store = StateStore::open(config.path()).unwrap();
        thread::scope(|scope| {
            for folder in &folders {
                scope.spawn(|| FolderHistory::new(&store).open(folder.path(), 1).unwrap());
            }
        });
        let recent = FolderHistory::new(&store).recent().unwrap();
        assert_eq!(recent.len(), folders.len());
    }

    #[test]
    fn missing_folders_are_hidden_and_broken_lists_ignored() {
        let config = tempfile::tempdir().unwrap();
        let store = StateStore::open(config.path()).unwrap();
        let history = FolderHistory::new(&store);
        let gone = tempfile::tempdir().unwrap();
        history.open(gone.path(), 1).unwrap();
        drop(gone);
        assert!(history.recent().unwrap().is_empty());
        assert_eq!(history.last().unwrap(), None);

        store
            .set(RECENT_FOLDERS_KEY, Value::String("nonsense".into()))
            .unwrap();
        assert!(history.recent().unwrap().is_empty());
        assert!(history.set_last(Path::new("/no/such/folder")).is_err());
    }
}
