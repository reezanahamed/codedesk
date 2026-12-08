//! The folder watcher on a real temp folder: create / delete / rename / write.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use core_fs::{FileSystem, FsChange, LocalFs, canonical_root};
use tempfile::TempDir;

/// Far above the debounce (100–400 ms) so slow CI machines pass.
const WAIT: Duration = Duration::from_secs(5);
/// No report for this long: everything before has been reported.
const QUIET: Duration = Duration::from_millis(600);

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    watch: Box<dyn core_fs::DirWatch>,
    changes: mpsc::Receiver<FsChange>,
}

fn start() -> Fixture {
    let dir = TempDir::new().unwrap();
    let root = canonical_root(dir.path()).unwrap();
    fs::create_dir(root.join("sub")).unwrap();
    let (sender, changes) = mpsc::channel();
    let mut watch = LocalFs
        .watch(Box::new(move |change| {
            let _ = sender.send(change);
        }))
        .unwrap();
    watch.set_dirs(std::slice::from_ref(&root)).unwrap();
    let fixture = Fixture {
        _dir: dir,
        root,
        watch,
        changes,
    };
    settle(&fixture);
    fixture
}

/// Skips the reports of everything that happened so far.
fn settle(fixture: &Fixture) {
    while fixture.changes.recv_timeout(QUIET).is_ok() {}
}

/// Collects reports until one lists `dir` (other reports may come first).
fn wait_for_dir(fixture: &Fixture, dir: &PathBuf) -> FsChange {
    loop {
        let change = fixture
            .changes
            .recv_timeout(WAIT)
            .expect("no change reported");
        if change.dirs.contains(dir) {
            return change;
        }
    }
}

#[test]
fn create_delete_and_rename_report_the_parent() {
    let fixture = start();
    let root = fixture.root.clone();

    fs::write(root.join("new.txt"), "x").unwrap();
    wait_for_dir(&fixture, &root);

    fs::rename(root.join("new.txt"), root.join("renamed.txt")).unwrap();
    wait_for_dir(&fixture, &root);

    fs::remove_file(root.join("renamed.txt")).unwrap();
    wait_for_dir(&fixture, &root);
}

#[test]
fn content_write_reports_content_only() {
    let fixture = start();
    let file = fixture.root.join("a.txt");
    fs::write(&file, "1").unwrap();
    wait_for_dir(&fixture, &fixture.root);

    fs::write(&file, "2").unwrap();
    let change = fixture
        .changes
        .recv_timeout(WAIT)
        .expect("no change reported");
    assert_eq!(change.content_dirs, [fixture.root]);
}

#[test]
fn only_listed_folders_are_watched() {
    let mut fixture = start();
    let sub = fixture.root.join("sub");

    // Not watched yet: a change inside `sub` is not reported.
    fs::write(sub.join("early.txt"), "x").unwrap();
    assert!(fixture.changes.recv_timeout(QUIET).is_err());

    fixture
        .watch
        .set_dirs(&[fixture.root.clone(), sub.clone()])
        .unwrap();
    settle(&fixture);
    fs::write(sub.join("late.txt"), "x").unwrap();
    wait_for_dir(&fixture, &sub);

    // Dropped from the list: no more reports for it.
    fixture.watch.set_dirs(&[fixture.root.clone()]).unwrap();
    settle(&fixture);
    fs::write(sub.join("ignored.txt"), "x").unwrap();
    assert!(fixture.changes.recv_timeout(QUIET).is_err());
}

/// The UI lists a folder a moment before it asks to watch it.
#[test]
fn a_newly_watched_folder_counts_as_changed() {
    let mut fixture = start();
    let sub = fixture.root.join("sub");
    fs::write(sub.join("between.txt"), "x").unwrap();
    let dirs = [fixture.root.clone(), sub.clone()];
    fixture.watch.set_dirs(&dirs).unwrap();
    let change = wait_for_dir(&fixture, &sub);
    // Only the new folder, and a file open in the viewer is checked too.
    assert_eq!(change.dirs, std::slice::from_ref(&sub));
    assert_eq!(change.content_dirs, [sub]);

    // The same folders again: nothing new to report.
    fixture.watch.set_dirs(&dirs).unwrap();
    assert!(fixture.changes.recv_timeout(QUIET).is_err());
}

#[test]
fn missing_folders_are_skipped() {
    let mut fixture = start();
    let gone = fixture.root.join("gone");
    assert!(
        fixture
            .watch
            .set_dirs(&[fixture.root.clone(), gone])
            .is_ok()
    );
}

/// `sub` is watched, replaced by `replace`, and must still be watched.
fn still_watched_after(replace: impl Fn(&std::path::Path)) {
    let mut fixture = start();
    let sub = fixture.root.join("sub");
    fixture
        .watch
        .set_dirs(&[fixture.root.clone(), sub.clone()])
        .unwrap();
    settle(&fixture);
    replace(&fixture.root);
    // The new folder itself counts as changed: files may already be in it.
    wait_for_dir(&fixture, &sub);
    settle(&fixture);
    fs::write(sub.join("later.txt"), "x").unwrap();
    wait_for_dir(&fixture, &sub);
}

#[test]
fn a_folder_deleted_and_created_again_is_still_watched() {
    still_watched_after(|root| {
        fs::remove_dir(root.join("sub")).unwrap();
        fs::create_dir(root.join("sub")).unwrap();
    });
}

#[test]
fn a_folder_created_again_much_later_is_still_watched() {
    still_watched_after(|root| {
        fs::remove_dir(root.join("sub")).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        fs::create_dir(root.join("sub")).unwrap();
    });
}

#[test]
fn a_folder_replaced_by_a_rename_is_still_watched() {
    still_watched_after(|root| {
        fs::create_dir(root.join("new")).unwrap();
        fs::rename(root.join("sub"), root.join("old")).unwrap();
        fs::rename(root.join("new"), root.join("sub")).unwrap();
    });
}

/// The opened folder itself is renamed: its own watch reports the folder above it
/// (the app turns that into "the root changed", and listing it then fails).
#[test]
fn the_watched_folder_renamed_reports_the_folder_above() {
    let mut fixture = start();
    // Only `sub` is watched, like an opened folder whose parent isn't.
    let (above, sub) = (fixture.root.clone(), fixture.root.join("sub"));
    fixture.watch.set_dirs(std::slice::from_ref(&sub)).unwrap();
    settle(&fixture);
    fs::rename(&sub, above.join("moved")).unwrap();
    wait_for_dir(&fixture, &above);
}

/// Deleted and back after much longer than the debounce, with nothing watched above
/// it: tried again by itself, then reported and watched like before.
#[test]
fn the_watched_folder_deleted_and_back_much_later_is_watched_again() {
    let fixture = start();
    let root = fixture.root.clone();
    fs::remove_dir(root.join("sub")).unwrap();
    fs::remove_dir(&root).unwrap();
    settle(&fixture);
    std::thread::sleep(Duration::from_secs(1));
    fs::create_dir(&root).unwrap();
    wait_for_dir(&fixture, &root);
    settle(&fixture);
    fs::write(root.join("later.txt"), "x").unwrap();
    wait_for_dir(&fixture, &root);
}
