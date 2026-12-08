//! `LocalFs` + path validation on a real temp folder.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Instant;

use core_common::limits::{VIEWER_MAX_FILE_BYTES, VIEWER_MAX_IMAGE_BYTES};
use core_fs::{
    EntryKind, FileContent, FileSystem, FsError, LocalFs, ReadMode, canonical_root, resolve_inside,
};
use tempfile::TempDir;

fn temp_root() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = canonical_root(dir.path()).unwrap();
    (dir, root)
}

fn names(root: &Path, dir: &Path) -> Vec<(String, EntryKind, bool)> {
    LocalFs
        .list_dir(root, dir)
        .unwrap()
        .entries
        .into_iter()
        .map(|e| (e.name, e.kind, e.symlink))
        .collect()
}

#[test]
fn lists_folders_first_in_natural_order_without_dot_git() {
    let (_dir, root) = temp_root();
    for file in ["b.ts", "a10.ts", "a2.ts", ".env"] {
        fs::write(root.join(file), "x").unwrap();
    }
    for folder in ["src", ".git", "assets"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let listed: Vec<String> = names(&root, &root).into_iter().map(|e| e.0).collect();
    assert_eq!(listed, ["assets", "src", ".env", "a2.ts", "a10.ts", "b.ts"]);
}

#[test]
fn symlinks_inside_are_followed_outside_are_other() {
    let (_dir, root) = temp_root();
    let (_outside_dir, outside) = temp_root();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("file.txt"), "x").unwrap();
    symlink(root.join("real"), root.join("link-dir")).unwrap();
    symlink(root.join("file.txt"), root.join("link-file")).unwrap();
    symlink(&outside, root.join("link-out")).unwrap();
    symlink(root.join("missing"), root.join("link-broken")).unwrap();
    assert_eq!(
        names(&root, &root),
        [
            ("link-dir".to_owned(), EntryKind::Dir, true),
            ("real".to_owned(), EntryKind::Dir, false),
            ("file.txt".to_owned(), EntryKind::File, false),
            ("link-broken".to_owned(), EntryKind::Other, true),
            ("link-file".to_owned(), EntryKind::File, true),
            ("link-out".to_owned(), EntryKind::Other, true),
        ]
    );
}

#[test]
fn resolve_inside_rejects_escapes() {
    let (_dir, root) = temp_root();
    let (_outside_dir, outside) = temp_root();
    fs::create_dir_all(root.join("src/auth")).unwrap();
    symlink(&outside, root.join("out")).unwrap();

    assert_eq!(resolve_inside(&root, "").unwrap(), root);
    assert_eq!(
        resolve_inside(&root, "src/auth").unwrap(),
        root.join("src/auth")
    );
    assert!(matches!(
        resolve_inside(&root, "../"),
        Err(FsError::OutsideRoot)
    ));
    assert!(matches!(
        resolve_inside(&root, "src/../../x"),
        Err(FsError::OutsideRoot)
    ));
    assert!(matches!(
        resolve_inside(&root, "out"),
        Err(FsError::OutsideRoot)
    ));
    assert!(matches!(
        resolve_inside(&root, "/etc"),
        Err(FsError::InvalidPath)
    ));
    assert!(matches!(
        resolve_inside(&root, "nope"),
        Err(FsError::NotFound)
    ));
}

#[test]
fn list_errors_for_missing_and_file() {
    let (_dir, root) = temp_root();
    fs::write(root.join("f"), "x").unwrap();
    assert!(matches!(
        LocalFs.list_dir(&root, &root.join("nope")),
        Err(FsError::NotFound)
    ));
    assert!(matches!(
        LocalFs.list_dir(&root, &root.join("f")),
        Err(FsError::NotAFolder)
    ));
}

#[test]
fn canonical_root_checks_folder() {
    let (_dir, root) = temp_root();
    fs::write(root.join("f"), "x").unwrap();
    assert!(matches!(
        canonical_root(&root.join("f")),
        Err(FsError::NotAFolder)
    ));
    assert!(matches!(
        canonical_root(Path::new("relative")),
        Err(FsError::InvalidPath)
    ));
    assert!(matches!(
        canonical_root(&root.join("nope")),
        Err(FsError::NotFound)
    ));
}

#[test]
fn stat_reports_kind_and_size() {
    let (_dir, root) = temp_root();
    fs::write(root.join("f"), "hello").unwrap();
    let stat = LocalFs.stat(&root.join("f")).unwrap();
    assert_eq!(stat.kind, EntryKind::File);
    assert_eq!(stat.size, 5);
    assert!(stat.modified_ms > 0);
    assert_eq!(LocalFs.stat(&root).unwrap().kind, EntryKind::Dir);
}

/// Budget: 10k-entry folder, first paint ≤ 150 ms (tech-spec §8). The Rust part
/// must be a small share of that in a release build (measured: 24–28 ms). A debug
/// build is about 4× slower, so there the limit only catches big mistakes; run
/// this with `--release` before a release.
const LIST_10K_LIMIT_MS: u128 = if cfg!(debug_assertions) { 250 } else { 50 };

#[test]
fn ten_thousand_entries_list_fast() {
    let (_dir, root) = temp_root();
    for i in 0..10_000 {
        fs::write(root.join(format!("file{i}.txt")), "").unwrap();
    }
    // Fastest of a few runs: other work on the machine only ever makes it slower,
    // so this measures our code and not how busy the machine is.
    let elapsed = (0..5)
        .map(|_| {
            let start = Instant::now();
            let listing = LocalFs.list_dir(&root, &root).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(listing.entries.len(), 10_000);
            assert_eq!(listing.entries[2].name, "file2.txt");
            elapsed
        })
        .min()
        .unwrap();
    eprintln!("listing took {elapsed:?}");
    assert!(
        elapsed.as_millis() < LIST_10K_LIMIT_MS,
        "listing took {elapsed:?}"
    );
}

fn read(root: &Path, name: &str, mode: ReadMode) -> FileContent {
    LocalFs
        .read_file(&root.join(name), mode, None)
        .unwrap()
        .content
        .unwrap()
}

fn text(text: &str, lossy: bool) -> FileContent {
    FileContent::Text {
        text: text.into(),
        lossy,
        truncated: false,
    }
}

#[test]
fn read_file_text_and_invalid_utf8() {
    let (_dir, root) = temp_root();
    fs::write(root.join("a.ts"), "const é = 1\n").unwrap();
    fs::write(root.join("bom.txt"), b"\xef\xbb\xbfhi").unwrap();
    fs::write(root.join("latin1.txt"), b"caf\xe9!").unwrap();
    fs::write(root.join("empty"), "").unwrap();
    let whole = ReadMode::Whole;
    assert_eq!(read(&root, "a.ts", whole), text("const é = 1\n", false));
    assert_eq!(read(&root, "bom.txt", whole), text("hi", false));
    assert_eq!(read(&root, "latin1.txt", whole), text("caf\u{fffd}!", true));
    assert_eq!(read(&root, "empty", whole), text("", false));
}

#[test]
fn read_file_image_and_binary() {
    let (_dir, root) = temp_root();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    fs::write(root.join("logo.png"), png).unwrap();
    fs::write(root.join("app.wasm"), b"\0asm\x01\0\0\0").unwrap();
    assert_eq!(
        read(&root, "logo.png", ReadMode::Whole),
        FileContent::Image { mime: "image/png" }
    );
    assert_eq!(LocalFs.read_image(&root.join("logo.png")).unwrap(), png);
    assert_eq!(
        read(&root, "app.wasm", ReadMode::Whole),
        FileContent::Binary
    );
    assert!(matches!(
        LocalFs.read_image(&root.join("app.wasm")),
        Err(FsError::NotAnImage)
    ));
}

#[test]
fn read_file_too_large_and_first_part() {
    let (_dir, root) = temp_root();
    let limit = usize::try_from(VIEWER_MAX_FILE_BYTES).unwrap();
    // The limit falls in the middle of the 3-byte `€`.
    let mut big = "a".repeat(limit - 1);
    big.push_str("€ and more");
    fs::write(root.join("big.json"), &big).unwrap();
    fs::write(root.join("exact.txt"), "b".repeat(limit)).unwrap();

    assert_eq!(
        read(&root, "big.json", ReadMode::Whole),
        FileContent::TooLarge
    );
    let FileContent::Text {
        text,
        lossy,
        truncated,
    } = read(&root, "big.json", ReadMode::FirstPart)
    else {
        panic!("expected text");
    };
    assert_eq!(text.len(), limit - 1);
    assert!(truncated && !lossy);
    assert!(matches!(
        read(&root, "exact.txt", ReadMode::Whole),
        FileContent::Text {
            truncated: false,
            ..
        }
    ));
}

#[test]
fn big_images_and_binaries_are_binary_not_too_large() {
    let (_dir, root) = temp_root();
    for (name, head, size) in [
        ("photo.jpg", b"\xff\xd8\xff\xe0", VIEWER_MAX_IMAGE_BYTES + 1),
        ("disk.img", b"\0\0\0\0", VIEWER_MAX_FILE_BYTES + 1),
    ] {
        fs::write(root.join(name), head).unwrap();
        let file = fs::OpenOptions::new()
            .write(true)
            .open(root.join(name))
            .unwrap();
        file.set_len(size).unwrap();
        assert_eq!(read(&root, name, ReadMode::Whole), FileContent::Binary);
    }
    assert!(matches!(
        LocalFs.read_image(&root.join("photo.jpg")),
        Err(FsError::NotAnImage)
    ));
}

#[test]
fn read_file_skips_unchanged_versions() {
    let (_dir, root) = temp_root();
    let file = root.join("a.txt");
    fs::write(&file, "one").unwrap();
    let first = LocalFs.read_file(&file, ReadMode::Whole, None).unwrap();
    let again = LocalFs
        .read_file(&file, ReadMode::Whole, Some(first.version))
        .unwrap();
    assert_eq!(again.content, None);
    fs::write(&file, "three").unwrap();
    let changed = LocalFs
        .read_file(&file, ReadMode::Whole, Some(first.version))
        .unwrap();
    assert_eq!(changed.content, Some(text("three", false)));
}

/// A named pipe would block the reader for good; folders aren't files either.
#[test]
fn read_file_rejects_everything_but_regular_files() {
    let (_dir, root) = temp_root();
    let pipe = root.join("pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    for path in [&root, &pipe] {
        assert!(matches!(
            LocalFs.read_file(path, ReadMode::Whole, None),
            Err(FsError::NotAFile)
        ));
    }
    assert!(matches!(
        LocalFs.read_file(&root.join("nope"), ReadMode::Whole, None),
        Err(FsError::NotFound)
    ));
}
