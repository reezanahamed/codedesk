use super::*;
use std::sync::mpsc;
use std::time::Duration;

use core_fs::{ChangeCallback, DirListing, FileRead, FileVersion, FsStat, LocalFs, ReadMode};
use core_git::LocalGit;

#[test]
fn routes_tree_and_git_changes() {
    let root = Path::new("/r");
    let git = Path::new("/r/.git");
    let change = FsChange {
        dirs: vec![
            PathBuf::from("/r"),
            PathBuf::from("/r/src"),
            PathBuf::from("/r/.git"),
            PathBuf::from("/elsewhere"),
        ],
        content_dirs: vec![PathBuf::from("/r/lib"), PathBuf::from("/r/.git")],
        ..FsChange::default()
    };
    assert_eq!(
        route_change(root, Some(git), &[], &change),
        Routed {
            dirs: vec![String::new(), "src".into()],
            content_dirs: vec!["lib".into()],
            git: true,
            ..Routed::default()
        }
    );
    let git_only = FsChange {
        dirs: vec![PathBuf::from("/r/.git")],
        ..FsChange::default()
    };
    assert_eq!(
        route_change(root, Some(git), &[], &git_only),
        Routed {
            git: true,
            ..Routed::default()
        }
    );
}

/// The open folder itself renamed or deleted: its own watch says so with the folder
/// above it, which counts as a change of the root (it then fails to list: an error).
#[test]
fn a_change_above_the_root_is_a_change_of_the_root() {
    let root = Path::new("/r/shop");
    let change = FsChange {
        dirs: vec![PathBuf::from("/r")],
        watch_error: Some("inotify limit".into()),
        ..FsChange::default()
    };
    let routed = route_change(root, None, &[], &change);
    assert_eq!(routed.dirs, [""]);
    assert_eq!(routed.watch_error.as_deref(), Some("inotify limit"));
}

#[test]
fn a_folder_shown_through_a_symlink_is_reported_by_its_shown_path_too() {
    let root = Path::new("/r");
    let aliases = [Alias {
        real: PathBuf::from("/r/releases/1"),
        shown: "current".into(),
    }];
    let change = FsChange {
        dirs: vec![PathBuf::from("/r/releases/1")],
        content_dirs: vec![PathBuf::from("/r/releases/1")],
        ..FsChange::default()
    };
    let routed = route_change(root, None, &aliases, &change);
    assert_eq!(routed.dirs, ["releases/1", "current"]);
    assert_eq!(routed.content_dirs, ["releases/1", "current"]);
}

struct Recorder {
    fs: mpsc::Sender<Vec<String>>,
    git: mpsc::Sender<()>,
}

impl WatchEvents for Recorder {
    fn fs_changed(&self, _watch_id: WatchId, change: Routed) {
        let _ = self.fs.send(change.dirs);
    }
    fn git_status(&self, _watch_id: WatchId, _status: GitStatus) {
        let _ = self.git.send(());
    }
}

/// Far above the debounce (100–400 ms) so slow machines pass.
const WAIT: Duration = Duration::from_secs(5);
/// No report for this long: everything before has been reported.
const QUIET: Duration = Duration::from_millis(1000);

struct Events {
    fs: mpsc::Receiver<Vec<String>>,
    git: mpsc::Receiver<()>,
}

const HERE: Location = Location::Local;

/// Local git everywhere; `fs` here, `server` for every server.
fn places_of(fs: Arc<dyn FileSystem>, server: Arc<dyn FileSystem>) -> Places {
    let git: Arc<dyn GitStatusProvider> = Arc::new(LocalGit::default());
    Arc::new(move |location: Location| Place {
        fs: if location.is_local() {
            Arc::clone(&fs)
        } else {
            Arc::clone(&server)
        },
        git: Arc::clone(&git),
    })
}

fn registry_on(fs: impl FileSystem + 'static) -> (WatchRegistry, Events) {
    registry_with(places_of(Arc::new(fs), Arc::new(Unreachable)))
}

fn registry_with(places: Places) -> (WatchRegistry, Events) {
    let (fs_sender, fs_events) = mpsc::channel();
    let (git_sender, git_events) = mpsc::channel();
    let recorder = Recorder {
        fs: fs_sender,
        git: git_sender,
    };
    let registry = WatchRegistry::new(places, Arc::new(recorder));
    let events = Events {
        fs: fs_events,
        git: git_events,
    };
    (registry, events)
}

fn registry() -> (WatchRegistry, Events) {
    registry_on(LocalFs)
}

type SetDirs = dyn Fn(&[PathBuf]) -> Result<(), FsError> + Send + Sync;

/// `LocalFs`, but changing the watched folders does what the test wants.
#[derive(Clone)]
struct FakeWatchFs(Arc<SetDirs>);

impl std::fmt::Debug for FakeWatchFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeWatchFs")
    }
}

impl DirWatch for FakeWatchFs {
    fn set_dirs(&mut self, dirs: &[PathBuf]) -> Result<(), FsError> {
        (self.0)(dirs)
    }
}

impl FileSystem for FakeWatchFs {
    fn open_root(&self, path: &Path) -> Result<PathBuf, FsError> {
        LocalFs.open_root(path)
    }
    fn resolve(&self, root: &Path, rel: &str) -> Result<PathBuf, FsError> {
        LocalFs.resolve(root, rel)
    }
    fn list_dir(&self, root: &Path, dir: &Path) -> Result<DirListing, FsError> {
        LocalFs.list_dir(root, dir)
    }
    fn stat(&self, path: &Path) -> Result<FsStat, FsError> {
        LocalFs.stat(path)
    }
    fn read_file(
        &self,
        path: &Path,
        mode: ReadMode,
        known: Option<FileVersion>,
    ) -> Result<FileRead, FsError> {
        LocalFs.read_file(path, mode, known)
    }
    fn read_image(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        LocalFs.read_image(path)
    }
    fn watch(&self, _on_change: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError> {
        Ok(Box::new(self.clone()))
    }
}

#[test]
fn only_open_roots_can_be_read() {
    let (registry, _events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    let text = root.to_string_lossy().into_owned();

    assert!(matches!(
        registry.resolve(HERE, &text, ""),
        Err(FsError::RootNotOpen)
    ));
    let opened = registry.open(HERE, &root).unwrap();
    assert_eq!(opened.root, text);
    assert_eq!(
        registry.resolve(HERE, &text, "src").unwrap().path,
        root.join("src")
    );
    assert!(matches!(
        registry.resolve(HERE, &text, "../"),
        Err(FsError::OutsideRoot)
    ));
    assert!(matches!(
        registry.resolve(HERE, "/", "etc"),
        Err(FsError::RootNotOpen)
    ));

    registry.close(opened.watch_id);
    assert!(registry.is_empty());
    assert!(matches!(
        registry.resolve(HERE, &text, ""),
        Err(FsError::RootNotOpen)
    ));
}

#[test]
fn find_files_only_answers_for_files_inside_the_root() {
    let (registry, _events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.ts"), "x").unwrap();
    let text = root.to_string_lossy().into_owned();
    let ask = [
        "src/a.ts".to_owned(),
        format!("{text}/src/../src/a.ts"),
        "src".to_owned(),
        "src/nope.ts".to_owned(),
        "../../etc/passwd".to_owned(),
        "/etc/passwd".to_owned(),
    ];
    assert!(matches!(
        registry.find_files(HERE, &text, &ask),
        Err(FsError::RootNotOpen)
    ));
    registry.open(HERE, &root).unwrap();
    let found = Some("src/a.ts".to_owned());
    assert_eq!(
        registry.find_files(HERE, &text, &ask).unwrap(),
        [found.clone(), found, None, None, None, None]
    );
    let many = vec!["src/a.ts".to_owned(); FS_FIND_FILES_MAX + 1];
    let answers = registry.find_files(HERE, &text, &many).unwrap();
    assert_eq!(answers.len(), many.len());
    assert_eq!(answers.last(), Some(&None));
}

/// Opened through a symlink: the terminal's `$PWD` has the link's name.
#[test]
fn find_files_knows_paths_through_the_link_the_folder_was_opened_with() {
    let (registry, _events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    let real = dir.path().canonicalize().unwrap().join("releases-1");
    std::fs::create_dir_all(real.join("src")).unwrap();
    std::fs::write(real.join("src/a.ts"), "x").unwrap();
    let link = dir.path().canonicalize().unwrap().join("current");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    registry.open(HERE, &link).unwrap();
    let spelled = link.to_string_lossy().into_owned();
    let ask = [
        format!("{spelled}/src/a.ts"),
        format!("{}/src/a.ts", real.display()),
    ];
    let found = Some("src/a.ts".to_owned());
    assert_eq!(
        registry.find_files(HERE, &spelled, &ask).unwrap(),
        [found.clone(), found]
    );
}

/// The whole way: a real watch, a folder expanded through a symlink, a new file in it.
#[test]
fn a_folder_expanded_through_a_symlink_updates_by_itself() {
    let (registry, events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("releases/1")).unwrap();
    std::os::unix::fs::symlink("releases/1", root.join("current")).unwrap();
    let opened = registry.open(HERE, &root).unwrap();
    registry
        .set_dirs(opened.watch_id, &["current".into()])
        .unwrap();
    while events.fs.recv_timeout(QUIET).is_ok() {}

    std::fs::write(root.join("releases/1/new.ts"), "x").unwrap();
    loop {
        let dirs = events.fs.recv_timeout(WAIT).expect("no fs://changed");
        if dirs.contains(&"current".to_owned()) {
            break;
        }
    }
}

#[test]
fn watched_folders_report_relative_dirs() {
    let (registry, events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    let opened = registry.open(HERE, &root).unwrap();
    registry
        .set_dirs(opened.watch_id, &["src".into(), "../x".into()])
        .unwrap();
    // `src` is reported once because it is newly watched.
    while events.fs.recv_timeout(QUIET).is_ok() {}

    std::fs::write(root.join("src/new.ts"), "x").unwrap();
    loop {
        let dirs = events.fs.recv_timeout(WAIT).expect("no fs://changed");
        if dirs.contains(&"src".to_owned()) {
            break;
        }
    }
}

/// Local git whose first repo check times out (a slow network drive).
#[derive(Debug, Default)]
struct SlowFirstCheck(std::sync::atomic::AtomicBool);

impl GitStatusProvider for SlowFirstCheck {
    fn repo(&self, dir: &Path) -> Result<Option<core_git::RepoInfo>, core_git::GitError> {
        if !self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(core_git::GitError::Timeout);
        }
        LocalGit::default().repo(dir)
    }
    fn status(&self, dir: &Path) -> Result<GitStatus, core_git::GitError> {
        LocalGit::default().status(dir)
    }
    fn current_git_dir(&self, root: &Path, known: Option<&Path>) -> Option<PathBuf> {
        core_git::current_git_dir_by(self, root, known, |path| {
            match std::fs::canonicalize(path) {
                Ok(real) if real.is_dir() => core_git::PathLook::Dir(real),
                Ok(_) => core_git::PathLook::Other,
                Err(_) => core_git::PathLook::Missing,
            }
        })
    }
}

#[test]
fn a_failed_first_repo_check_is_tried_again() {
    let dir = tempfile::TempDir::new().unwrap();
    let repo = dir.path().canonicalize().unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::create_dir(repo.join("src")).unwrap();
    let git: Arc<dyn GitStatusProvider> = Arc::new(SlowFirstCheck::default());
    let places: Places = Arc::new(move |_| Place {
        fs: Arc::new(LocalFs),
        git: Arc::clone(&git),
    });
    let (registry, events) = registry_with(places);
    let opened = registry.open(HERE, &repo.join("src")).unwrap();
    let session = registry.session(opened.watch_id).unwrap();
    assert_eq!(session.folders().git_dir, None, "the first check failed");

    std::fs::write(repo.join("src/a.ts"), "x").unwrap();
    events.fs.recv_timeout(WAIT).expect("no fs://changed");
    assert_eq!(session.folders().git_dir, Some(repo.join(".git")));
}

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn a_repo_made_while_the_folder_is_open_updates_the_marks() {
    let (registry, events) = registry();
    let dir = tempfile::TempDir::new().unwrap();
    registry.open(HERE, dir.path()).unwrap();
    git(dir.path(), &["init", "-q"]);
    events.git.recv_timeout(WAIT).expect("no status after init");
    while events.git.recv_timeout(QUIET).is_ok() {}

    // Changes only files inside `.git`.
    git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "x"]);
    events.git.recv_timeout(WAIT).expect("commit not seen");
    while events.git.recv_timeout(QUIET).is_ok() {}

    // A new repo in place of the old one.
    std::fs::remove_dir_all(dir.path().join(".git")).unwrap();
    while events.git.recv_timeout(QUIET).is_ok() {}
    git(dir.path(), &["init", "-q"]);
    while events.git.recv_timeout(QUIET).is_ok() {}
    git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "x"]);
    events.git.recv_timeout(WAIT).expect("second repo not seen");
}

#[test]
fn a_folder_without_live_updates_can_still_be_used() {
    let limit = || Err(FsError::Watch("inotify limit".into()));
    let (registry, _events) = registry_on(FakeWatchFs(Arc::new(move |_| limit())));
    let dir = tempfile::TempDir::new().unwrap();
    let opened = registry
        .open(HERE, dir.path())
        .expect("the folder must open");
    assert!(registry.resolve(HERE, &opened.root, "").is_ok());
    let json = serde_json::to_value(&opened).unwrap();
    assert_eq!(json["watchError"]["code"], "fs_watch");
}

#[test]
fn a_slow_folder_does_not_block_the_others() {
    let slow = tempfile::TempDir::new().unwrap();
    std::fs::create_dir(slow.path().join("sub")).unwrap();
    let fast = tempfile::TempDir::new().unwrap();
    let (entered, in_set_dirs) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    let (registry, _events) = registry_on(FakeWatchFs(Arc::new(move |dirs| {
        if dirs.iter().any(|dir| dir.ends_with("sub")) {
            let _ = entered.send(());
            let _ = released.lock().unwrap().recv();
        }
        Ok(())
    })));
    let registry = Arc::new(registry);
    let slow_id = registry.open(HERE, slow.path()).unwrap().watch_id;
    let fast_root = registry.open(HERE, fast.path()).unwrap().root;

    let stuck = Arc::clone(&registry);
    let stuck = std::thread::spawn(move || stuck.set_dirs(slow_id, &["sub".into()]));
    in_set_dirs.recv_timeout(WAIT).unwrap();

    let (done, finished) = mpsc::channel();
    let other = Arc::clone(&registry);
    std::thread::spawn(move || {
        let resolved = other.resolve(HERE, &fast_root, "").is_ok();
        // Closing the stuck folder must not wait for it either.
        other.close(slow_id);
        let _ = done.send(resolved);
    });
    let answer = finished.recv_timeout(QUIET);
    drop(release);
    stuck.join().unwrap().unwrap();
    assert_eq!(answer, Ok(true));
}

/// A server that can't be reached.
#[derive(Debug)]
struct Unreachable;

impl FileSystem for Unreachable {
    fn open_root(&self, _: &Path) -> Result<PathBuf, FsError> {
        Err(FsError::Offline)
    }
    fn resolve(&self, _: &Path, _: &str) -> Result<PathBuf, FsError> {
        Err(FsError::Offline)
    }
    fn list_dir(&self, _: &Path, _: &Path) -> Result<DirListing, FsError> {
        Err(FsError::Offline)
    }
    fn stat(&self, _: &Path) -> Result<FsStat, FsError> {
        Err(FsError::Offline)
    }
    fn read_file(
        &self,
        _: &Path,
        _: ReadMode,
        _: Option<FileVersion>,
    ) -> Result<FileRead, FsError> {
        Err(FsError::Offline)
    }
    fn read_image(&self, _: &Path) -> Result<Vec<u8>, FsError> {
        Err(FsError::Offline)
    }
    fn watch(&self, _: ChangeCallback) -> Result<Box<dyn DirWatch>, FsError> {
        Err(FsError::Offline)
    }
}

#[test]
fn a_folder_is_open_only_at_its_location() {
    // The "server" is this disk too, through its own file system object.
    let server: Arc<dyn FileSystem> = Arc::new(LocalFs);
    let (registry, _events) = registry_with(places_of(Arc::new(LocalFs), Arc::clone(&server)));
    let there = Location::Remote {
        connection_id: core_common::ConnectionId::new(),
    };
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let opened = registry.open(there, dir.path()).unwrap();

    let file = registry.resolve(there, &opened.root, "a.txt").unwrap();
    assert!(Arc::ptr_eq(&file.fs, &server));
    // The same path on this computer isn't open.
    assert!(matches!(
        registry.resolve(HERE, &opened.root, "a.txt"),
        Err(FsError::RootNotOpen)
    ));
    let other = Location::Remote {
        connection_id: core_common::ConnectionId::new(),
    };
    assert!(matches!(
        registry.resolve(other, &opened.root, ""),
        Err(FsError::RootNotOpen)
    ));
    assert!(registry.git_status(there, &opened.root).is_ok());
}

#[test]
fn an_unreachable_server_folder_does_not_open() {
    let (registry, _events) = registry();
    let there = Location::Remote {
        connection_id: core_common::ConnectionId::new(),
    };
    let dir = tempfile::TempDir::new().unwrap();
    assert!(matches!(
        registry.open(there, dir.path()),
        Err(FsError::Offline)
    ));
}
