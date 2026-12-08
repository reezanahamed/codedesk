//! `SftpFs` against a real OpenSSH server (the current user on 127.0.0.1), so
//! the server sees the same disk: every answer is compared with `LocalFs`.
//! Skipped if there is no `sshd` (`ATERMINAL_TEST_SSHD` can name one).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use common::sshd::{Sshd, sshd_program};
use common::{Client, Script, new_key};
use core_common::limits::VIEWER_MAX_FILE_BYTES;
use core_fs::{EntryKind, FileContent, FileSystem, FsError, LocalFs, ReadMode};
use core_ssh::{Answer, SftpFs};
use tokio::runtime::Handle;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest of the picture";

/// A folder with every kind of entry, and a folder next to it that must stay out of reach.
fn tree(base: &Path) -> PathBuf {
    let root = base.join("shop");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(base.join("secret")).unwrap();
    fs::write(base.join("secret/key.txt"), "no").unwrap();
    fs::write(root.join("src/a.ts"), "hello").unwrap();
    for name in ["b10.txt", "b2.txt"] {
        fs::write(root.join(name), name).unwrap();
    }
    fs::write(root.join("bin.dat"), b"ab\0cd").unwrap();
    let big = usize::try_from(VIEWER_MAX_FILE_BYTES).unwrap() + 1;
    fs::write(root.join("big.txt"), "x".repeat(big)).unwrap();
    fs::write(root.join("pic.png"), PNG).unwrap();
    symlink(root.join("src"), root.join("inside")).unwrap();
    symlink(base.join("secret"), root.join("outside")).unwrap();
    symlink(root.join("nope"), root.join("broken")).unwrap();
    root.canonicalize().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn files_on_a_server_look_like_local_ones() {
    let Some(program) = sshd_program() else {
        println!("skipped: no sshd");
        return;
    };
    let (key, client) = (new_key(), Client::new());
    let server = Sshd::new(program, &key, None);
    server.wait_until_up().await;
    let host = server.host(&client, &key);
    let script = Script::new([Answer::Yes]);
    let connection = client.connector().connect(&host, &script).await.unwrap();
    let remote = SftpFs::open(&connection, Handle::current()).await.unwrap();
    let base = tempfile::tempdir().unwrap();
    let root = tree(base.path());
    // The file system waits for the server: like the app, from a blocking thread.
    tokio::task::spawn_blocking(move || {
        roots_and_paths(&remote, &root);
        listings(&remote, &root);
        contents(&remote, &root);
        changes(&remote, &root);
    })
    .await
    .unwrap();
    connection.disconnect().await;
}

fn roots_and_paths(remote: &SftpFs, root: &Path) {
    assert_eq!(remote.open_root(root).unwrap(), root);
    assert_eq!(remote.open_root(&root.join("src/..")).unwrap(), root);
    assert!(matches!(
        remote.open_root(Path::new("shop")),
        Err(FsError::InvalidPath)
    ));
    assert!(matches!(
        remote.open_root(&root.join("b2.txt")),
        Err(FsError::NotAFolder)
    ));
    assert!(matches!(
        remote.open_root(&root.join("nope/x")),
        Err(FsError::NotFound)
    ));

    assert_eq!(remote.resolve(root, "").unwrap(), root);
    assert_eq!(
        remote.resolve(root, "src/a.ts").unwrap(),
        root.join("src/a.ts")
    );
    // A link inside the folder is followed, one leading out is refused.
    assert_eq!(
        remote.resolve(root, "inside/a.ts").unwrap(),
        root.join("src/a.ts")
    );
    for escape in [
        "outside/key.txt",
        "outside",
        "../secret",
        "src/../../secret",
    ] {
        assert!(
            matches!(remote.resolve(root, escape), Err(FsError::OutsideRoot)),
            "{escape} got out"
        );
    }
    assert!(matches!(
        remote.resolve(root, "/etc"),
        Err(FsError::InvalidPath)
    ));
    assert!(matches!(
        remote.resolve(root, "a\0b"),
        Err(FsError::InvalidPath)
    ));
}

fn listings(remote: &SftpFs, root: &Path) {
    let listing = remote.list_dir(root, root).unwrap();
    assert_eq!(listing, LocalFs.list_dir(root, root).unwrap());
    let shown: Vec<(&str, EntryKind, bool)> = listing
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.kind, entry.symlink))
        .collect();
    assert_eq!(
        shown,
        [
            ("inside", EntryKind::Dir, true),
            ("src", EntryKind::Dir, false),
            ("b2.txt", EntryKind::File, false),
            ("b10.txt", EntryKind::File, false),
            ("big.txt", EntryKind::File, false),
            ("bin.dat", EntryKind::File, false),
            ("broken", EntryKind::Other, true),
            ("outside", EntryKind::Other, true),
            ("pic.png", EntryKind::File, false),
        ]
    );
    let src = root.join("src");
    assert_eq!(
        remote.list_dir(root, &src).unwrap(),
        LocalFs.list_dir(root, &src).unwrap()
    );
    assert!(matches!(
        remote.list_dir(root, &root.join("b2.txt")),
        Err(FsError::NotAFolder)
    ));
    assert!(matches!(
        remote.list_dir(root, &root.join("nope")),
        Err(FsError::NotFound)
    ));

    // Many parts asked at once (OpenSSH answers 100 names each): all of them,
    // each once, the same as here (the polling watch lists the same way).
    let big = root.join("src/many");
    fs::create_dir(&big).unwrap();
    for index in 0..5_050 {
        fs::write(big.join(format!("f{index}.txt")), "").unwrap();
    }
    let listing = remote.list_dir(root, &big).unwrap();
    assert_eq!(listing.entries.len(), 5_050);
    assert_eq!(listing, LocalFs.list_dir(root, &big).unwrap());
    fs::remove_dir_all(&big).unwrap();
}

fn contents(remote: &SftpFs, root: &Path) {
    let text = root.join("src/a.ts");
    let stat = remote.stat(&text).unwrap();
    let local = LocalFs.stat(&text).unwrap();
    assert_eq!((stat.kind, stat.size), (local.kind, local.size));
    // Whole seconds on SFTP.
    assert_eq!(stat.modified_ms, local.modified_ms / 1000 * 1000);
    assert_eq!(remote.stat(root).unwrap().size, 0);

    // Every file reads as it does locally; a known version isn't read again.
    for name in ["src/a.ts", "bin.dat", "big.txt", "pic.png", "b2.txt"] {
        let path = root.join(name);
        let read = remote.read_file(&path, ReadMode::Whole, None).unwrap();
        let local = LocalFs.read_file(&path, ReadMode::Whole, None).unwrap();
        assert_eq!(read.content, local.content, "{name}");
        let again = remote.read_file(&path, ReadMode::Whole, Some(read.version));
        assert_eq!(again.unwrap().content, None, "{name}");
    }
    let read = remote.read_file(&text, ReadMode::Whole, None).unwrap();
    assert!(matches!(read.content, Some(FileContent::Text { text, .. }) if text == "hello"));
    let big = root.join("big.txt");
    assert_eq!(
        remote
            .read_file(&big, ReadMode::Whole, None)
            .unwrap()
            .content,
        Some(FileContent::TooLarge)
    );
    let first = remote.read_file(&big, ReadMode::FirstPart, None).unwrap();
    let Some(FileContent::Text {
        text, truncated, ..
    }) = first.content
    else {
        panic!("not text");
    };
    assert!(truncated);
    assert_eq!(text.len() as u64, VIEWER_MAX_FILE_BYTES);

    assert_eq!(remote.read_image(&root.join("pic.png")).unwrap(), PNG);
    let not_image = remote.read_image(&root.join("src/a.ts"));
    assert!(matches!(not_image, Err(FsError::NotAnImage)));
    assert!(matches!(
        remote.read_file(&root.join("src"), ReadMode::Whole, None),
        Err(FsError::NotAFile)
    ));
    assert!(matches!(
        remote.read_file(&root.join("nope"), ReadMode::Whole, None),
        Err(FsError::NotFound)
    ));
}

/// The polling watch notices what changes on the server (rounds every 2 s).
fn changes(remote: &SftpFs, root: &Path) {
    const WAIT: Duration = Duration::from_secs(15);
    let (sender, changes) = mpsc::channel();
    let mut watch = remote
        .watch(Box::new(move |change| {
            let _ = sender.send(change);
        }))
        .unwrap();
    let src = root.join("src");
    watch.set_dirs(&[root.to_path_buf(), src.clone()]).unwrap();
    let next = || changes.recv_timeout(WAIT).expect("no change reported");
    // Newly watched folders are reported first.
    assert_eq!(next().dirs, [root.to_path_buf(), src.clone()]);

    // A file written (another size: change times are whole seconds).
    fs::write(src.join("a.ts"), "hello, server").unwrap();
    let written = next();
    assert_eq!(
        (written.dirs, written.content_dirs),
        (vec![], vec![src.clone()])
    );

    // A file created.
    fs::write(root.join("new.txt"), "x").unwrap();
    let created = next();
    assert_eq!(created.dirs, [root.to_path_buf()]);
}
