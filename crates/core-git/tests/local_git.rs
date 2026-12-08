//! `LocalGit` against real temp repos. Skipped (passes) when git isn't installed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use core_git::{GitRefresher, GitStatusProvider, LocalGit, Mark};
use tempfile::TempDir;

fn git_available() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// A repo with one commit: `src/auth.ts`, `old.ts`, `keep.ts`, `.gitignore`.
fn repo() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    git(&root, &["init", "-q"]);
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/auth.ts"), "a").unwrap();
    fs::write(root.join("old.ts"), "o").unwrap();
    fs::write(root.join("keep.ts"), "k").unwrap();
    fs::write(root.join(".gitignore"), "node_modules/\n*.log\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "first"]);
    (dir, root)
}

#[test]
fn modified_added_deleted_untracked_ignored_and_branch() {
    if !git_available() {
        return;
    }
    let (_dir, root) = repo();
    fs::write(root.join("src/auth.ts"), "changed").unwrap();
    fs::write(root.join("new.ts"), "n").unwrap();
    git(&root, &["add", "new.ts"]);
    fs::remove_file(root.join("old.ts")).unwrap();
    fs::write(root.join("notes.txt"), "u").unwrap();
    fs::create_dir_all(root.join("scratch/deep")).unwrap();
    fs::write(root.join("scratch/deep/x.txt"), "u").unwrap();
    fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    fs::write(root.join("node_modules/pkg/index.js"), "i").unwrap();
    fs::write(root.join("debug.log"), "l").unwrap();

    let status = LocalGit::default().status(&root).unwrap();
    assert!(status.repo);
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.marks.get("src/auth.ts"), Some(&Mark::M));
    assert_eq!(status.marks.get("new.ts"), Some(&Mark::A));
    assert_eq!(status.marks.get("old.ts"), Some(&Mark::D));
    assert_eq!(status.marks.get("notes.txt"), Some(&Mark::U));
    assert_eq!(status.marks.get("scratch/"), Some(&Mark::U));
    assert_eq!(status.marks.get("keep.ts"), None);
    assert!(status.ignored.contains(&"node_modules/".to_owned()));
    assert!(status.ignored.contains(&"debug.log".to_owned()));
    assert!(!status.truncated);
}

#[test]
fn subfolder_paths_are_relative_to_the_opened_folder() {
    if !git_available() {
        return;
    }
    let (_dir, root) = repo();
    fs::write(root.join("src/auth.ts"), "changed").unwrap();
    fs::write(root.join("keep.ts"), "changed").unwrap();

    let status = LocalGit::default().status(&root.join("src")).unwrap();
    let keys: Vec<&String> = status.marks.keys().collect();
    assert_eq!(keys, ["auth.ts"]);

    let repo = LocalGit::default()
        .repo(&root.join("src"))
        .unwrap()
        .unwrap();
    assert_eq!(repo.prefix, "src/");
    assert_eq!(repo.git_dir, root.join(".git"));
}

#[test]
fn current_git_dir_follows_new_and_deleted_repos() {
    if !git_available() {
        return;
    }
    let (_dir, root) = repo();
    let sub = root.join("src");
    let find = |dir: &Path, known: Option<&Path>| LocalGit::default().current_git_dir(dir, known);
    let outer = root.join(".git");
    assert_eq!(find(&root, None).as_ref(), Some(&outer));
    // The repo above stays, until the folder gets its own.
    assert_eq!(find(&sub, Some(&outer)).as_ref(), Some(&outer));
    git(&sub, &["init", "-q"]);
    let own = sub.join(".git");
    assert_eq!(find(&sub, Some(&outer)).as_ref(), Some(&own));
    fs::remove_dir_all(&own).unwrap();
    assert_eq!(find(&sub, Some(&own)).as_ref(), Some(&outer));
    // A worktree's `.git` is a file.
    let tree = TempDir::new().unwrap();
    let tree = tree.path().canonicalize().unwrap().join("tree");
    git(&root, &["worktree", "add", "-q", tree.to_str().unwrap()]);
    let found = find(&tree, None).unwrap();
    assert!(found.starts_with(outer.join("worktrees")));
    assert_eq!(find(&tree, Some(&found)), Some(found));
}

#[test]
fn not_a_repo_has_no_marks() {
    if !git_available() {
        return;
    }
    let dir = TempDir::new().unwrap();
    // A folder outside any repo (temp dirs are not inside one).
    let status = LocalGit::default().status(dir.path()).unwrap();
    assert!(!status.repo);
    assert!(status.branch.is_none());
    assert!(status.marks.is_empty());
    assert!(LocalGit::default().repo(dir.path()).unwrap().is_none());
}

#[test]
fn status_does_not_touch_the_index() {
    if !git_available() {
        return;
    }
    let (_dir, root) = repo();
    // Make the index stat info stale so a normal `git status` would rewrite it.
    fs::write(root.join("keep.ts"), "k").unwrap();
    let index = root.join(".git/index");
    let before = fs::metadata(&index).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    LocalGit::default().status(&root).unwrap();
    let after = fs::metadata(&index).unwrap().modified().unwrap();
    assert_eq!(
        before, after,
        "git status rewrote the index (would loop the watcher)"
    );
}

#[test]
fn refresher_delivers_status_on_request() {
    if !git_available() {
        return;
    }
    let (_dir, root) = repo();
    fs::write(root.join("keep.ts"), "changed").unwrap();
    let (sender, receiver) = mpsc::channel();
    let refresher = GitRefresher::start(
        Arc::new(LocalGit::default()),
        root,
        Box::new(move |result| {
            let _ = sender.send(result);
        }),
    )
    .unwrap();
    assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());
    refresher.request();
    let status = receiver
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert_eq!(status.marks.get("keep.ts"), Some(&Mark::M));
    // Many requests at once → at most a couple of runs, not one per request.
    for _ in 0..20 {
        refresher.request();
    }
    let mut runs = 0;
    while receiver.recv_timeout(Duration::from_secs(2)).is_ok() {
        runs += 1;
    }
    assert!((1..=2).contains(&runs), "ran {runs} times");
}
