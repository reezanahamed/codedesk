//! `RemoteGit` against a real OpenSSH server (the current user on 127.0.0.1):
//! the same repo must give the same answers as `LocalGit`. Skipped without
//! `sshd` (`ATERMINAL_TEST_SSHD` can name one) or without git.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use common::sshd::{Sshd, sshd_program};
use common::{Client, Script, new_key};
use core_git::{GitStatus, GitStatusProvider, LocalGit, Mark};
use core_ssh::{Answer, RemoteGit, SftpFs};
use tokio::runtime::Handle;

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(done.status.success(), "git {args:?} failed");
}

fn git_available() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

/// A repo with a changed, a new, an ignored and an unchanged file.
fn repo(base: &Path) -> std::path::PathBuf {
    let root = base.join("shop");
    fs::create_dir_all(root.join("src")).unwrap();
    git(&root, &["init", "-q"]);
    fs::write(root.join(".gitignore"), "dist/\n").unwrap();
    fs::write(root.join("src/a.ts"), "a").unwrap();
    fs::write(root.join("same.txt"), "s").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "first"]);
    fs::write(root.join("src/a.ts"), "changed").unwrap();
    fs::write(root.join("src/new.ts"), "n").unwrap();
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::write(root.join("dist/out.js"), "o").unwrap();
    root.canonicalize().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn git_on_a_server_says_what_it_says_here() {
    let Some(program) = sshd_program() else {
        println!("skipped: no sshd");
        return;
    };
    if !git_available() {
        println!("skipped: no git");
        return;
    }
    let (key, client) = (new_key(), Client::new());
    let server = Sshd::new(program, &key, None);
    server.wait_until_up().await;
    let host = server.host(&client, &key);
    let script = Script::new([Answer::Yes]);
    let connection = Arc::new(client.connector().connect(&host, &script).await.unwrap());
    let files = Arc::new(SftpFs::open(&connection, Handle::current()).await.unwrap());
    let remote = RemoteGit::new(Arc::clone(&connection), files, Handle::current());
    let base = tempfile::tempdir().unwrap();
    let root = repo(base.path());
    let plain = base.path().canonicalize().unwrap().join("plain");
    fs::create_dir_all(&plain).unwrap();

    tokio::task::spawn_blocking(move || {
        let local = LocalGit::default();
        let src = root.join("src");
        for dir in [&root, &src, &plain] {
            assert_eq!(remote.repo(dir).unwrap(), local.repo(dir).unwrap());
            assert_eq!(remote.status(dir).unwrap(), local.status(dir).unwrap());
        }
        let status = remote.status(&root).unwrap();
        assert_eq!(status.marks.get("src/a.ts"), Some(&Mark::M));
        assert_eq!(status.marks.get("src/new.ts"), Some(&Mark::U));
        assert_eq!(remote.status(&plain).unwrap(), GitStatus::not_a_repo());
        assert_eq!(remote.repo(&root.join("gone")).unwrap(), None);

        // The git folder, found the same way.
        let outer = root.join(".git");
        for (dir, known) in [(&root, None), (&src, Some(outer.as_path())), (&plain, None)] {
            assert_eq!(
                remote.current_git_dir(dir, known),
                local.current_git_dir(dir, known)
            );
        }
        assert_eq!(remote.current_git_dir(&root, None), Some(outer));
    })
    .await
    .unwrap();
    connection.disconnect().await;
}
