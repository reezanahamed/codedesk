//! `ServerFiles` against a real OpenSSH server that stops and starts again:
//! offline while it is gone, working again after the reconnect, and the
//! polling watch reports what changed meanwhile. Skipped without `sshd`
//! (`ATERMINAL_TEST_SSHD` can name one).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::sshd::{Events, LIMIT, Sshd, sftp_server_program, sshd_program};
use common::{Client, Script, new_key};
use core_fs::{DirScanner, FileSystem, FsChange, FsError};
use core_git::GitStatusProvider;
use core_ssh::{Answer, ConnectionEvents, ConnectionManager, ServerFiles};
use tokio::runtime::Handle;
use tokio::task::spawn_blocking;

/// Above a polling round (2 s) plus a reconnect.
const WAIT: Duration = Duration::from_secs(20);

fn names(files: &ServerFiles, root: &Path) -> Vec<String> {
    let listing = files.list_dir(root, root).unwrap();
    listing
        .entries
        .into_iter()
        .map(|entry| entry.name)
        .collect()
}

/// Waits for a report that names `dir` as changed.
fn changed(changes: &Receiver<FsChange>, dir: &Path) {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let change = changes.recv_timeout(left).expect("no change reported");
        if change.dirs.iter().any(|changed| changed == dir) {
            return;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn server_files_survive_a_reconnect() {
    let Some(program) = sshd_program() else {
        println!("skipped: no sshd");
        return;
    };
    let (key, client) = (new_key(), Client::new());
    let mut server = Sshd::new(program, &key, None);
    server.wait_until_up().await;
    let host = server.host(&client, &key);
    let events = Arc::new(Events {
        helpers: &[],
        states: Mutex::default(),
        helpers_seen: Mutex::default(),
        script: Arc::new(Script::new([Answer::Yes])),
    });
    let manager = ConnectionManager::with_delays(
        client.connector(),
        Arc::clone(&events) as Arc<dyn ConnectionEvents>,
        vec![Duration::from_millis(100); 100],
    );
    let id = manager.connect(host).await.unwrap();
    let files = manager.files(id, Handle::current());
    let base = tempfile::tempdir().unwrap();
    fs::write(base.path().join("a.txt"), "a").unwrap();
    let root = base.path().canonicalize().unwrap();

    // Working: list, git, and a watch on the root.
    let (sender, changes) = mpsc::channel();
    let (files, root, mut watch, changes) = spawn_blocking(move || {
        let root = files.open_root(&root).unwrap();
        assert_eq!(names(&files, &root), ["a.txt"]);
        // The folder picker: home, and folders (links too, wherever they lead).
        let home = std::env::var("HOME").unwrap();
        assert_eq!(
            files.home().unwrap(),
            Path::new(&home).canonicalize().unwrap()
        );
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir(root.join("src")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
        let (found, folders) = files.folders(&root.join("src/..")).unwrap();
        assert_eq!(
            (found, folders),
            (root.clone(), vec!["linked".into(), "src".into()])
        );
        assert!(matches!(
            files.folders(&root.join("a.txt")),
            Err(FsError::NotAFolder)
        ));
        fs::remove_file(root.join("linked")).unwrap();
        fs::remove_dir(root.join("src")).unwrap();
        assert!(files.repo(&root).unwrap().is_none());
        let mut watch = files
            .watch(Box::new(move |change| {
                let _ = sender.send(change);
            }))
            .unwrap();
        watch.set_dirs(std::slice::from_ref(&root)).unwrap();
        changed(&changes, &root);
        (files, root, watch, changes)
    })
    .await
    .unwrap();

    // Gone: offline, and a file appears meanwhile.
    server.stop();
    let (files, root) = spawn_blocking(move || {
        let deadline = Instant::now() + LIMIT;
        while !matches!(files.list_dir(&root, &root), Err(FsError::Offline)) {
            assert!(Instant::now() < deadline, "never offline");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(files.status(&root).is_err());
        assert_eq!(files.current_git_dir(&root, None), None);
        fs::write(root.join("b.txt"), "b").unwrap();
        (files, root)
    })
    .await
    .unwrap();

    // Back: a new SFTP channel, and the watch reports the new file.
    server.start_again();
    events.connected(2).await;
    spawn_blocking(move || {
        assert_eq!(names(&files, &root), ["a.txt", "b.txt"]);
        changed(&changes, &root);
        watch.set_dirs(&[]).unwrap();
    })
    .await
    .unwrap();
    manager.shutdown().await;
}

/// The SFTP process on the server ends while the connection stays: the watch's
/// next round opens a new channel instead of failing until a reconnect (review
/// 12.11b #2).
#[tokio::test(flavor = "multi_thread")]
async fn the_watch_replaces_a_dead_sftp_channel() {
    let Some((program, sftp)) = sshd_program().and_then(|sshd| {
        let sftp = sftp_server_program(&sshd)?;
        Some((sshd, sftp))
    }) else {
        println!("skipped: no sshd with sftp-server");
        return;
    };
    let (key, client) = (new_key(), Client::new());
    let server = Sshd::with_sftp(program, &key, None, Some(&sftp));
    server.wait_until_up().await;
    let events = Arc::new(Events {
        helpers: &[],
        states: Mutex::default(),
        helpers_seen: Mutex::default(),
        script: Arc::new(Script::new([Answer::Yes])),
    });
    let manager = ConnectionManager::new(
        client.connector(),
        Arc::clone(&events) as Arc<dyn ConnectionEvents>,
    );
    let id = manager.connect(server.host(&client, &key)).await.unwrap();
    let files = manager.files(id, Handle::current());
    let base = tempfile::tempdir().unwrap();
    let root = base.path().canonicalize().unwrap();

    spawn_blocking(move || {
        let dirs = [files.open_root(&root).unwrap()];
        assert!(files.scan(&dirs)[0].is_ok());
        // Only the SFTP process: the connection stays.
        let killed = Command::new("pkill")
            .args(["-KILL", "-f", &sftp.display().to_string()])
            .status()
            .unwrap();
        assert!(killed.success());
        let deadline = Instant::now() + LIMIT;
        while files.scan(&dirs)[0].is_ok() {
            assert!(
                Instant::now() < deadline,
                "the dead channel is never noticed"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let again = files.scan(&dirs);
        assert!(again[0].is_ok(), "{again:?}");
    })
    .await
    .unwrap();
    manager.shutdown().await;
}
