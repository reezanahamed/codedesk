//! Open folders: one watch per file-panel folder (tabs in the same folder share
//! one, decided by the frontend). Each watch is a file watch on the shown
//! folders plus a background git status. The open watches are also the list of
//! "opened roots" that every fs path is checked against (tech-spec §7).
//!
//! A folder is on this computer or on a server ([`Location`]); each open folder
//! has the file system and git of its place, so nothing below cares which.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use core_common::limits::{FS_FIND_FILES_MAX, GIT_REPO_RETRY_INTERVAL};
use core_common::{Location, WatchId};
use core_fs::{
    ChangeCallback, DirWatch, EntryKind, FileSystem, FsChange, FsError, relative_text, tidy_path,
};
use core_git::{GitRefresher, GitStatus, GitStatusProvider};

use crate::error::AppError;

/// Sends `fs://changed` / `git://status` (the app's event emitter; a fake in tests).
pub trait WatchEvents: Send + Sync + 'static {
    /// Folders (relative to the root) with changed entries or file contents.
    fn fs_changed(&self, watch_id: WatchId, change: Routed);
    /// A fresh git status for the watched folder.
    fn git_status(&self, watch_id: WatchId, status: GitStatus);
}

/// What a file change means for one watch.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Routed {
    /// Folders to re-list, relative to the root (`""` = root).
    pub dirs: Vec<String>,
    /// Folders with a written file, relative to the root (the viewer re-checks its file).
    pub content_dirs: Vec<String>,
    /// Git marks may have changed.
    pub git: bool,
    /// Events were lost: re-list everything.
    pub rescan: bool,
    /// Watching some folder failed: it won't update by itself (shown once).
    pub watch_error: Option<String>,
}

/// A folder the UI shows through a symlink inside the root: its real path (what
/// changes report) and the path the UI knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// Canonical.
    pub real: PathBuf,
    /// Relative to the root, as the UI asked for it.
    pub shown: String,
}

/// Splits a change into folders to re-list and "refresh git". Changes inside the
/// git folder (commit, stage, checkout) only refresh git. A folder shown through a
/// symlink is reported with the path the UI knows too.
#[must_use]
pub fn route_change(
    root: &Path,
    git_dir: Option<&Path>,
    aliases: &[Alias],
    change: &FsChange,
) -> Routed {
    let mut routed = Routed {
        // Every reported change can change a mark.
        git: true,
        rescan: change.rescan,
        watch_error: change.watch_error.clone(),
        ..Routed::default()
    };
    let in_tree = |dirs: &[PathBuf]| -> Vec<String> {
        let mut found = Vec::new();
        for dir in dirs {
            if git_dir.is_some_and(|git| dir.starts_with(git)) {
                continue;
            }
            found.extend(relative_text(root, dir));
            let same = aliases.iter().filter(|alias| alias.real == *dir);
            found.extend(same.map(|alias| alias.shown.clone()));
        }
        found
    };
    routed.dirs = in_tree(&change.dirs);
    // The root's own watch reports the root renamed or deleted with the folder above.
    let above = |dir: &PathBuf| root.starts_with(dir) && dir != root;
    if change.dirs.iter().any(above) && !routed.dirs.iter().any(String::is_empty) {
        routed.dirs.push(String::new());
    }
    routed.content_dirs = in_tree(&change.content_dirs);
    routed
}

/// The file system and git of one place (this computer, or one server).
#[derive(Debug, Clone)]
pub struct Place {
    /// Files there.
    pub fs: Arc<dyn FileSystem>,
    /// Git there.
    pub git: Arc<dyn GitStatusProvider>,
}

/// Gives the [`Place`] of a [`Location`].
pub type Places = Arc<dyn Fn(Location) -> Place + Send + Sync>;

/// A path checked inside an open folder, with the file system to use for it.
#[derive(Debug)]
pub struct Resolved {
    /// Canonical root of the open folder.
    pub root: PathBuf,
    /// The checked path inside it.
    pub path: PathBuf,
    /// The folder's file system.
    pub fs: Arc<dyn FileSystem>,
}

struct Session {
    location: Location,
    root: PathBuf,
    place: Place,
    git: GitRefresher,
    /// A lock of its own: a slow folder must not block the others.
    folders: Mutex<Folders>,
}

#[derive(Default)]
struct Folders {
    /// `None`: live updates couldn't start.
    watch: Option<Box<dyn DirWatch>>,
    git_dir: Option<PathBuf>,
    /// The last check of the root's repo failed (a timeout, a slow drive): check
    /// again from then on. `None`: `git_dir` is right.
    repo_retry: Option<Instant>,
    /// Folders shown besides the root.
    shown: Vec<PathBuf>,
    /// The ones of them shown through a symlink.
    aliases: Vec<Alias>,
}

impl Folders {
    /// Watches the root, the git folder and the shown folders.
    fn apply(&mut self, root: &Path) -> Result<(), FsError> {
        let mut all = vec![root.to_path_buf()];
        all.extend(self.git_dir.clone());
        all.extend(self.shown.iter().cloned());
        let watch = self.watch.as_mut();
        watch.map_or_else(
            || Err(FsError::Watch("live updates are off".into())),
            |watch| watch.set_dirs(&all),
        )
    }
}

impl Session {
    fn folders(&self) -> MutexGuard<'_, Folders> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The git folder to leave out of the tree. A repo made (or deleted) while the
    /// folder is open is noticed here.
    fn update_git_dir(&self, git: &dyn GitStatusProvider) -> Option<PathBuf> {
        let mut folders = self.folders();
        let git_dir = match folders.repo_retry {
            Some(at) if Instant::now() < at => None,
            Some(_) => match git.repo(&self.root) {
                Ok(repo) => {
                    folders.repo_retry = None;
                    repo.map(|repo| repo.git_dir)
                }
                Err(error) => {
                    tracing::warn!(%error, "couldn't check the folder's git repo again");
                    folders.repo_retry = Some(Instant::now() + GIT_REPO_RETRY_INTERVAL);
                    None
                }
            },
            None => git.current_git_dir(&self.root, folders.git_dir.as_deref()),
        };
        if git_dir != folders.git_dir {
            folders.git_dir.clone_from(&git_dir);
            if let Err(error) = folders.apply(&self.root) {
                tracing::warn!(%error, "couldn't watch the git folder");
            }
        }
        git_dir
    }
}

/// Receives the changes of one watch. Holds the session weakly: it owns the watch.
fn on_change(
    session: Weak<Session>,
    events: Arc<dyn WatchEvents>,
    watch_id: WatchId,
) -> ChangeCallback {
    Box::new(move |change| {
        let Some(session) = session.upgrade() else {
            return;
        };
        let git_dir = session.update_git_dir(session.place.git.as_ref());
        let aliases = session.folders().aliases.clone();
        let routed = route_change(&session.root, git_dir.as_deref(), &aliases, &change);
        if routed.git {
            session.git.request();
        }
        let news = !routed.dirs.is_empty() || !routed.content_dirs.is_empty();
        if news || routed.rescan || routed.watch_error.is_some() {
            events.fs_changed(watch_id, routed);
        }
    })
}

/// All open watches.
pub struct WatchRegistry {
    places: Places,
    events: Arc<dyn WatchEvents>,
    sessions: Mutex<HashMap<WatchId, Arc<Session>>>,
}

impl std::fmt::Debug for WatchRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchRegistry").finish_non_exhaustive()
    }
}

/// Result of [`WatchRegistry::open`].
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedWatch {
    /// Id for `fs_watch_dirs` / `fs_unwatch` and in events.
    pub watch_id: WatchId,
    /// Canonical root path.
    pub root: String,
    /// Live updates don't work (e.g. the inotify limit); the folder can still be used.
    pub watch_error: Option<AppError>,
}

impl WatchRegistry {
    /// An empty registry. `places` gives the file system and git of a location.
    pub fn new(places: Places, events: Arc<dyn WatchEvents>) -> Self {
        Self {
            places,
            events,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    /// Only for quick work: every file access needs this lock.
    fn sessions(&self) -> MutexGuard<'_, HashMap<WatchId, Arc<Session>>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn session(&self, watch_id: WatchId) -> Result<Arc<Session>, FsError> {
        let session = self.sessions().get(&watch_id).cloned();
        session.ok_or(FsError::RootNotOpen)
    }

    /// Opens `root` (an absolute folder at `location`): watches it and starts git
    /// status. Blocking (runs `git rev-parse`). Without live updates the folder
    /// still opens.
    ///
    /// # Errors
    /// The folder doesn't exist / isn't a folder, the server can't be reached, or
    /// no thread can start.
    pub fn open(&self, location: Location, root: &Path) -> Result<OpenedWatch, FsError> {
        let place = (self.places)(location);
        let root = place.fs.open_root(root)?;
        let (git_dir, repo_retry) = match place.git.repo(&root) {
            Ok(repo) => (repo.map(|repo| repo.git_dir), None),
            Err(error) => {
                tracing::warn!(%error, "couldn't check the folder's git repo");
                // The next file change tries again.
                (None, Some(Instant::now()))
            }
        };
        let watch_id = WatchId::new();

        let events = Arc::clone(&self.events);
        let git = GitRefresher::start(
            Arc::clone(&place.git),
            root.clone(),
            Box::new(move |result| match result {
                Ok(status) => events.git_status(watch_id, status),
                Err(error) => tracing::warn!(%error, "git status failed"),
            }),
        )
        .map_err(FsError::from)?;
        let session = Arc::new(Session {
            location,
            root: root.clone(),
            place,
            git,
            folders: Mutex::new(Folders {
                git_dir,
                repo_retry,
                ..Folders::default()
            }),
        });
        let watch_error = self.start_watch(&session, watch_id).err().map(|error| {
            tracing::warn!(%error, "the folder has no live updates");
            AppError::from(error)
        });
        self.sessions().insert(watch_id, session);
        Ok(OpenedWatch {
            watch_id,
            root: root.to_string_lossy().into_owned(),
            watch_error,
        })
    }

    fn start_watch(&self, session: &Arc<Session>, watch_id: WatchId) -> Result<(), FsError> {
        let watch = session.place.fs.watch(on_change(
            Arc::downgrade(session),
            Arc::clone(&self.events),
            watch_id,
        ))?;
        let mut folders = session.folders();
        folders.watch = Some(watch);
        folders.apply(&session.root)
    }

    /// Watch the root plus these folders (relative to it); the rest stop being
    /// watched. Folders that are gone or outside the root are skipped.
    ///
    /// # Errors
    /// Unknown watch, or some folder couldn't be watched (inotify limit).
    pub fn set_dirs(&self, watch_id: WatchId, dirs: &[String]) -> Result<(), FsError> {
        let session = self.session(watch_id)?;
        // Before the lock: on a server every check waits for it.
        let (mut shown, mut aliases) = (Vec::new(), Vec::new());
        for rel in dirs {
            let Ok(real) = session.place.fs.resolve(&session.root, rel) else {
                continue;
            };
            if relative_text(&session.root, &real).as_deref() != Some(rel.as_str()) {
                let shown = rel.clone();
                aliases.push(Alias {
                    real: real.clone(),
                    shown,
                });
            }
            shown.push(real);
        }
        let mut folders = session.folders();
        folders.shown = shown;
        folders.aliases = aliases;
        folders.apply(&session.root)
    }

    /// Stops a watch. Unknown ids are ignored (already closed).
    pub fn close(&self, watch_id: WatchId) {
        // Dropped after the lock is released: ending a watch can take time.
        let closed = self.sessions().remove(&watch_id);
        drop(closed);
    }

    /// Asks for a fresh git status of a watch (window got focus, Refresh button).
    ///
    /// # Errors
    /// Unknown watch.
    pub fn refresh_git(&self, watch_id: WatchId) -> Result<(), FsError> {
        self.session(watch_id)?.git.request();
        Ok(())
    }

    /// The open folder `root` at `location`. `root` is the path the folder was
    /// opened with or its canonical form.
    fn open_session(&self, location: Location, root: &str) -> Result<Arc<Session>, FsError> {
        let at = |root: &Path| {
            let sessions = self.sessions();
            let mut open = sessions.values();
            open.find(|session| session.location == location && session.root == root)
                .cloned()
        };
        if let Some(session) = at(Path::new(root)) {
            return Ok(session);
        }
        // Another spelling of an open folder (a symlink, a trailing `/`)?
        let place = (self.places)(location);
        let canonical = place.fs.open_root(Path::new(root));
        let canonical = canonical.map_err(|_| FsError::RootNotOpen)?;
        at(&canonical).ok_or(FsError::RootNotOpen)
    }

    /// Checks that `root` is an open folder at `location` and resolves `rel` inside it.
    ///
    /// # Errors
    /// [`FsError::RootNotOpen`], plus everything [`FileSystem::resolve`] returns.
    pub fn resolve(&self, location: Location, root: &str, rel: &str) -> Result<Resolved, FsError> {
        let session = self.open_session(location, root)?;
        let path = session.place.fs.resolve(&session.root, rel)?;
        Ok(Resolved {
            root: session.root.clone(),
            path,
            fs: Arc::clone(&session.place.fs),
        })
    }

    /// Which of these paths (as a program printed them in a terminal) are files
    /// inside the open folder `root`, in the same order. Anything else → `None`.
    ///
    /// # Errors
    /// [`FsError::RootNotOpen`].
    pub fn find_files(
        &self,
        location: Location,
        root: &str,
        paths: &[String],
    ) -> Result<Vec<Option<String>>, FsError> {
        let session = self.open_session(location, root)?;
        let fs = &session.place.fs;
        // Opened through a symlink, the terminal prints paths with the link's name.
        let spelled = Path::new(root);
        let find = |text: &String| {
            let rel = tidy_path(&session.root, text).or_else(|| tidy_path(spelled, text))?;
            let path = fs.resolve(&session.root, &rel).ok()?;
            let stat = fs.stat(&path).ok()?;
            (stat.kind == EntryKind::File).then_some(rel)
        };
        let checked = paths.iter().take(FS_FIND_FILES_MAX).map(find);
        let skipped = paths.iter().skip(FS_FIND_FILES_MAX).map(|_| None);
        Ok(checked.chain(skipped).collect())
    }

    /// Git status of the open folder `root` at `location`, now.
    ///
    /// # Errors
    /// [`FsError::RootNotOpen`] (as an [`AppError`]), or git failed.
    pub fn git_status(&self, location: Location, root: &str) -> Result<GitStatus, AppError> {
        let session = self.open_session(location, root)?;
        session.place.git.status(&session.root).map_err(|error| {
            tracing::warn!(%error, "git status failed");
            AppError::from(error)
        })
    }

    /// Number of open watches (tests, logs).
    pub fn len(&self) -> usize {
        self.sessions().len()
    }

    /// No open watches.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests;
