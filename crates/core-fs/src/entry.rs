//! What a folder listing returns.

use core_common::limits::FS_LIST_MAX_ENTRIES;
use serde::Serialize;

use crate::error::FsError;
use crate::sort::NaturalKey;

/// A file name as text, and whether it was valid UTF-8. Each byte that isn't is
/// written as `\xHH`, so two such names never become the same text (the usual
/// replacement character would: two rows with one key, or the wrong file). The
/// text is not the real name: such entries are shown, but can't be opened.
#[must_use]
pub fn name_text(bytes: &[u8]) -> (String, bool) {
    let mut text = String::with_capacity(bytes.len());
    let mut valid = true;
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        for byte in chunk.invalid() {
            valid = false;
            text.push_str(&format!("\\x{byte:02X}"));
        }
    }
    (text, valid)
}

/// Names never shown in the file panel. `.git` is git's own database: huge,
/// not meant to be browsed, and the source of constant change events.
pub const HIDDEN_NAMES: &[&str] = &[".git"];

/// What kind of thing an entry is (symlinks are followed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    /// A folder (can be expanded).
    Dir,
    /// A regular file.
    File,
    /// Anything else: a broken symlink, a symlink leading outside the opened
    /// folder, a socket, a device. Shown, but can't be expanded or opened.
    Other,
}

/// One entry of a folder. JSON: `{"name":"src","kind":"dir"}` (+ `"symlink":true`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FsEntry {
    /// File name (no path). Non-UTF-8 bytes are written as `\xHH` (see [`name_text`]).
    pub name: String,
    /// Folder, file or other.
    pub kind: EntryKind,
    /// The entry is a symbolic link (its `kind` is the target's).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub symlink: bool,
}

/// A folder's entries, sorted for the file panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    /// Folders first, then files; natural order inside each group.
    pub entries: Vec<FsEntry>,
    /// The folder had more entries than `FS_LIST_MAX_ENTRIES`; the rest is left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Sorts entries for the file panel: folders first, then natural name order
/// (style C, ui-spec §5.3).
pub fn sort_entries(entries: &mut [FsEntry]) {
    entries
        .sort_by_cached_key(|entry| (entry.kind != EntryKind::Dir, NaturalKey::new(&entry.name)));
}

/// Builds a listing the same way for every file system: hidden names left out,
/// cut at `FS_LIST_MAX_ENTRIES`, sorted. `items` are names with what the file
/// system knows about each; `describe` turns that into kind + "is a symlink",
/// or `None` to skip an entry that vanished meanwhile. It runs only for entries
/// that are shown, so slow checks (a symlink's target) happen as rarely as possible.
///
/// # Errors
/// The first error of `items`: half a list must not look like the whole folder.
pub fn collect_listing<T>(
    items: impl IntoIterator<Item = Result<(String, T), FsError>>,
    mut describe: impl FnMut(T) -> Option<(EntryKind, bool)>,
) -> Result<DirListing, FsError> {
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in items {
        let (name, raw) = item?;
        if HIDDEN_NAMES.contains(&name.as_str()) {
            continue;
        }
        if entries.len() >= FS_LIST_MAX_ENTRIES {
            truncated = true;
            break;
        }
        if let Some((kind, symlink)) = describe(raw) {
            entries.push(FsEntry {
                name,
                kind,
                symlink,
            });
        }
    }
    sort_entries(&mut entries);
    Ok(DirListing { entries, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: EntryKind) -> FsEntry {
        FsEntry {
            name: name.to_owned(),
            kind,
            symlink: false,
        }
    }

    #[test]
    fn names_that_are_not_utf8_stay_unique() {
        assert_eq!(name_text(b"plain.ts"), ("plain.ts".to_owned(), true));
        let (one, valid) = name_text(b"caf\xE9");
        assert_eq!((one.as_str(), valid), ("caf\\xE9", false));
        assert_ne!(name_text(b"caf\xE9").0, name_text(b"caf\xE8").0);
    }

    #[test]
    fn folders_first_then_natural_order() {
        let mut list = vec![
            entry("b.ts", EntryKind::File),
            entry("src", EntryKind::Dir),
            entry("a10.ts", EntryKind::File),
            entry("a2.ts", EntryKind::File),
            entry("assets", EntryKind::Dir),
            entry("sock", EntryKind::Other),
        ];
        sort_entries(&mut list);
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["assets", "src", "a2.ts", "a10.ts", "b.ts", "sock"]);
    }

    #[test]
    fn listing_hides_git_skips_vanished_and_sorts() {
        let items = [("b", Some(EntryKind::File)), (".git", Some(EntryKind::Dir))]
            .into_iter()
            .chain([("gone", None), ("a", Some(EntryKind::Dir))])
            .map(|(name, kind)| Ok((name.to_owned(), kind)));
        let listing = collect_listing(items, |kind| kind.map(|kind| (kind, false))).unwrap();
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert!(!listing.truncated);
    }

    #[test]
    fn listing_stops_at_the_limit() {
        let items = (0..=FS_LIST_MAX_ENTRIES).map(|i| Ok((i.to_string(), ())));
        let listing = collect_listing(items, |()| Some((EntryKind::File, false))).unwrap();
        assert_eq!(listing.entries.len(), FS_LIST_MAX_ENTRIES);
        assert!(listing.truncated);
    }

    #[test]
    fn listing_fails_on_a_read_error() {
        let items = [Ok(("a".to_owned(), ())), Err(FsError::PermissionDenied)];
        let listing = collect_listing(items, |()| Some((EntryKind::File, false)));
        assert!(matches!(listing, Err(FsError::PermissionDenied)));
    }

    #[test]
    fn json_is_small_and_camel_case() {
        let plain = serde_json::to_value(entry("src", EntryKind::Dir)).unwrap();
        assert_eq!(plain, serde_json::json!({ "name": "src", "kind": "dir" }));
        let link = FsEntry {
            symlink: true,
            ..entry("x", EntryKind::Other)
        };
        assert_eq!(
            serde_json::to_value(link).unwrap(),
            serde_json::json!({ "name": "x", "kind": "other", "symlink": true })
        );
    }
}
