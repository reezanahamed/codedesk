//! The daemon itself: who can reach it, when it starts and ends.
#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::Stdio;
use std::thread;

use common::{Server, wait_for};
use core_helper_proto::AttachFrom;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn only_the_user_can_reach_it_and_never_through_the_network() {
    let server = Server::new();
    let mut app = server.connect();
    app.spawn("sleep 100");
    assert_eq!(mode(&server.home.path().join(".aterm")), 0o700);
    assert_eq!(mode(&server.run_folder()), 0o700);
    assert_eq!(mode(&server.file(".sock").unwrap()), 0o600);
    assert_eq!(mode(&server.file(".lock").unwrap()), 0o600);

    // Every socket of the daemon is a Unix socket.
    let pid = server.daemons()[0];
    let unix = fs::read_to_string("/proc/net/unix").unwrap();
    let mut sockets = 0;
    for fd in fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten() {
        let Ok(target) = fs::read_link(fd.path()) else {
            continue;
        };
        let target = target.to_string_lossy().into_owned();
        if let Some(inode) = target.strip_prefix("socket:[") {
            let inode = inode.trim_end_matches(']');
            let is_unix = unix
                .lines()
                .any(|line| line.split_whitespace().nth(6) == Some(inode));
            assert!(is_unix, "{target}");
            sockets += 1;
        }
    }
    assert!(sockets >= 2, "{sockets}");
}

#[test]
fn it_is_independent_of_the_ssh_session() {
    let server = Server::new();
    let _app = server.connect();
    let pid = server.daemons()[0];
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    // After the name in brackets: state, parent, group, session, terminal.
    let fields: Vec<&str> = stat
        .rsplit(')')
        .next()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(fields[3], pid.to_string(), "a session of its own");
    assert_eq!(fields[4], "0", "no terminal");
    // Else the SSH server would wait for it.
    for fd in 0..3 {
        let target = fs::read_link(format!("/proc/{pid}/fd/{fd}")).unwrap();
        assert_eq!(target, Path::new("/dev/null"));
    }
}

#[test]
fn many_apps_at_once_start_one_daemon() {
    let server = Server::new();
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| server.connect().spawn("sleep 100"));
        }
    });
    assert_eq!(server.connect().list().len(), 8);
    wait_for("the others to leave", || {
        (server.daemons().len() == 1).then_some(())
    });
}

#[test]
fn a_crashed_daemon_is_replaced() {
    let server = Server::new();
    let mut app = server.connect();
    app.spawn("sleep 100");
    server.kill_daemons();
    assert!(app.hung_up());
    assert!(server.file(".sock").is_some(), "left over");
    assert!(server.connect().list().is_empty());
}

/// Finding 4 of the review: after `rm -rf ~/.aterm` the old daemon deleted the socket of
/// a new one, or stayed unreachable.
#[test]
fn it_can_be_reached_again_after_its_files_were_deleted() {
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("exec sleep 100");
    let running = |server: &Server| {
        wait_for("the session", || {
            let found = server.connect().list().iter().any(|s| s.session == session);
            found.then_some(())
        });
    };
    let socket = server.file(".sock").unwrap();
    fs::remove_file(&socket).unwrap();
    wait_for("a new socket", || socket.exists().then_some(()));
    running(&server);

    fs::remove_dir_all(server.home.path().join(".aterm")).unwrap();
    wait_for("a new folder", || socket.exists().then_some(()));
    assert_eq!(mode(&server.run_folder()), 0o700);
    running(&server);
    assert_eq!(server.daemons().len(), 1);
}

#[test]
fn an_unneeded_daemon_leaves_the_files_of_another_one_alone() {
    let server = Server::new();
    let mut old = server
        .command(&["daemon", "3"])
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the socket", || server.file(".sock"));
    fs::remove_dir_all(server.home.path().join(".aterm")).unwrap();
    // Takes its place, with a session that nobody shows.
    let session = server.connect().spawn("exec sleep 100");
    wait_for("the old one's end", || old.try_wait().unwrap());
    let list = server.connect().list();
    assert_eq!(
        list.iter().map(|s| s.session).collect::<Vec<_>>(),
        [session]
    );
}

/// Finding 7: an app that connected while the daemon was ending got no answer.
#[test]
fn an_app_that_meets_an_ending_daemon_tries_again() {
    let server = Server::new();
    server.connect();
    server.kill_daemons();
    let socket = server.file(".sock").unwrap();
    fs::remove_file(&socket).unwrap();
    let ending = UnixListener::bind(&socket).unwrap();
    thread::scope(|scope| {
        scope.spawn(move || {
            // Accepted by the system, but nobody will ever answer.
            let (app, _) = ending.accept().unwrap();
            drop((app, ending));
        });
        assert!(server.connect().list().is_empty());
    });
}

#[test]
fn it_ends_when_nothing_is_left_to_keep_alive() {
    let server = Server::new();
    let mut daemon = server
        .command(&["daemon", "1"])
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the socket", || server.file(".sock"));
    let mut app = server.connect();
    let session = app.spawn("read x");
    app.vanish();
    // A session without an app is a reason to stay...
    thread::sleep(std::time::Duration::from_millis(2500));
    assert!(daemon.try_wait().unwrap().is_none());
    // ...and so is an app without a session.
    let mut app = server.connect();
    app.attach(session, AttachFrom::Start);
    app.send(&core_helper_proto::ClientMessage::Kill { session });
    thread::sleep(std::time::Duration::from_millis(2500));
    assert!(daemon.try_wait().unwrap().is_none());
    app.vanish();
    let status = wait_for("the end", || daemon.try_wait().unwrap());
    assert!(status.success());
    assert!(server.file(".sock").is_none());
}
