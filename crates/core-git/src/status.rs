//! `git status --porcelain=v2 -z` output → marks for the file panel. Shared by
//! the local provider and (Phase 10) the remote one, which runs the same command
//! over SSH.

use std::collections::BTreeMap;

use core_common::limits::GIT_STATUS_MAX_MARKS;
use serde::Serialize;

/// The mark shown next to a file (ui-spec §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mark {
    /// Modified (also: type change, renamed/copied in place, merge conflict).
    M,
    /// Added (new in the index, or the new name of a rename).
    A,
    /// Deleted (from the index or the work tree; also the old name of a rename).
    D,
    /// Untracked.
    U,
}

/// Git facts for one opened folder. Paths are relative to that folder, `/`-separated;
/// a key ending in `/` is a whole folder (an untracked or ignored folder: everything
/// inside it counts). The key `""` is the opened folder itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    /// The folder is inside a git work tree (false: no marks, no branch).
    pub repo: bool,
    /// Current branch, or the short commit id when detached. `None` outside a repo.
    pub branch: Option<String>,
    /// Marked paths.
    pub marks: BTreeMap<String, Mark>,
    /// Paths git ignores (`.gitignore`); shown dimmed.
    pub ignored: Vec<String>,
    /// There were more than `GIT_STATUS_MAX_MARKS` marks or ignored paths (or too
    /// much output); the rest is left out.
    pub truncated: bool,
}

impl GitStatus {
    /// Status for a folder that isn't in a git repo (or when git can't be used).
    #[must_use]
    pub fn not_a_repo() -> Self {
        Self::default()
    }
}

/// Length of a short commit id, like `git log --oneline`.
const SHORT_OID_LEN: usize = 7;

// Fields before the path in porcelain v2 records, counting `XY`:
// `1 XY sub mH mI mW hH hI path`, `2 XY sub mH mI mW hH hI Xscore path`,
// `u XY sub m1 m2 m3 mW h1 h2 h3 path`.
const ORDINARY_FIELDS: usize = 7;
const RENAMED_FIELDS: usize = 8;
const UNMERGED_FIELDS: usize = 9;

/// Parses `git status --porcelain=v2 --branch -z` output.
///
/// `prefix` is the opened folder relative to the repo root (`git rev-parse
/// --show-prefix`, e.g. `"apps/web/"`, `""` at the root): paths are given
/// relative to the repo root and are made relative to the folder; paths outside
/// it are dropped.
#[must_use]
pub fn parse_porcelain_v2(output: &[u8], prefix: &str) -> GitStatus {
    let text = String::from_utf8_lossy(output);
    let mut status = GitStatus {
        repo: true,
        ..GitStatus::default()
    };
    let mut head: Option<String> = None;
    let mut oid: Option<String> = None;
    let mut records = text.split('\0');
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            if let Some(name) = header.strip_prefix("branch.head ") {
                head = Some(name.to_owned());
            } else if let Some(id) = header.strip_prefix("branch.oid ") {
                oid = Some(id.to_owned());
            }
            continue;
        }
        let Some((kind, rest)) = record.split_once(' ') else {
            continue;
        };
        match kind {
            "1" => {
                if let Some((xy, path)) = xy_and_path(rest, ORDINARY_FIELDS) {
                    add_mark(&mut status, prefix, path, mark_for(xy));
                }
            }
            "u" => {
                // A merge conflict: the file has conflict markers, whatever each
                // side did to it.
                if let Some((_, path)) = xy_and_path(rest, UNMERGED_FIELDS) {
                    add_mark(&mut status, prefix, path, Mark::M);
                }
            }
            "2" => {
                // Renamed/copied: the original path follows as its own record.
                let original = records.next();
                if let Some((xy, path)) = xy_and_path(rest, RENAMED_FIELDS) {
                    let mark = if xy.contains('D') { Mark::D } else { Mark::A };
                    add_mark(&mut status, prefix, path, mark);
                    if xy.starts_with('R')
                        && let Some(original) = original
                    {
                        add_mark(&mut status, prefix, original, Mark::D);
                    }
                }
            }
            "?" => add_mark(&mut status, prefix, rest, Mark::U),
            "!" => {
                if let Some(path) = rest.strip_prefix(prefix) {
                    if status.ignored.len() >= GIT_STATUS_MAX_MARKS {
                        status.truncated = true;
                    } else {
                        status.ignored.push(path.to_owned());
                    }
                }
            }
            _ => {}
        }
    }
    status.branch = branch_name(head, oid);
    status
}

/// `XY` (first field) and the path, which follows `fields` space-separated
/// fields (counting `XY`) and may itself contain spaces.
fn xy_and_path(rest: &str, fields: usize) -> Option<(&str, &str)> {
    let mut parts = rest.splitn(fields + 1, ' ');
    let xy = parts.next()?;
    let path = parts.nth(fields - 1)?;
    Some((xy, path))
}

/// Ordinary entry: index (X) and work tree (Y) state.
fn mark_for(xy: &str) -> Mark {
    if xy.contains('D') {
        Mark::D
    } else if xy.starts_with('A') {
        Mark::A
    } else {
        Mark::M
    }
}

fn add_mark(status: &mut GitStatus, prefix: &str, path: &str, mark: Mark) {
    // `""` is left when the opened folder itself is untracked.
    let Some(path) = path.strip_prefix(prefix) else {
        return;
    };
    if status.marks.len() >= GIT_STATUS_MAX_MARKS {
        status.truncated = true;
        return;
    }
    status.marks.insert(path.to_owned(), mark);
}

fn branch_name(head: Option<String>, oid: Option<String>) -> Option<String> {
    match head.as_deref() {
        Some("(detached)") | None => oid
            .filter(|id| id != "(initial)")
            .map(|id| id.chars().take(SHORT_OID_LEN).collect()),
        Some(_) => head,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "1111111111111111111111111111111111111111";

    fn ordinary(xy: &str, path: &str) -> String {
        format!("1 {xy} N... 100644 100644 100644 {HASH} {HASH} {path}")
    }

    fn output(records: &[String]) -> Vec<u8> {
        let mut text = records.join("\0");
        text.push('\0');
        text.into_bytes()
    }

    #[test]
    fn marks_for_each_kind() {
        let out = output(&[
            "# branch.oid abcdef1234567890".into(),
            "# branch.head main".into(),
            ordinary(".M", "src/auth.ts"),
            ordinary("M.", "staged.ts"),
            ordinary("A.", "tests/new.test.ts"),
            ordinary(".D", "old.ts"),
            ordinary("AD", "gone-before-commit.ts"),
            format!("2 R. N... 100644 100644 100644 {HASH} {HASH} R100 renamed.ts"),
            "was.ts".into(),
            format!("u UU N... 100644 100644 100644 100644 {HASH} {HASH} {HASH} conflict.ts"),
            "? notes.txt".into(),
            "? scratch/".into(),
            "! node_modules/".into(),
            "! debug.log".into(),
            "# a future header we don't know".into(),
        ]);
        let status = parse_porcelain_v2(&out, "");
        assert!(status.repo);
        assert_eq!(status.branch.as_deref(), Some("main"));
        let marks: Vec<(&str, Mark)> = status.marks.iter().map(|(p, m)| (p.as_str(), *m)).collect();
        assert_eq!(
            marks,
            [
                ("conflict.ts", Mark::M),
                ("gone-before-commit.ts", Mark::D),
                ("notes.txt", Mark::U),
                ("old.ts", Mark::D),
                ("renamed.ts", Mark::A),
                ("scratch/", Mark::U),
                ("src/auth.ts", Mark::M),
                ("staged.ts", Mark::M),
                ("tests/new.test.ts", Mark::A),
                ("was.ts", Mark::D),
            ]
        );
        assert_eq!(status.ignored, ["node_modules/", "debug.log"]);
        assert!(!status.truncated);
    }

    fn unmerged(xy: &str, path: &str) -> String {
        format!("u {xy} N... 100644 100644 100644 100644 {HASH} {HASH} {HASH} {path}")
    }

    /// "They deleted, you changed" leaves the file with conflict markers.
    #[test]
    fn every_merge_conflict_is_modified() {
        for xy in ["UU", "DU", "UD", "DD", "AA", "AU", "UA"] {
            let status = parse_porcelain_v2(&output(&[unmerged(xy, "a.ts")]), "");
            assert_eq!(status.marks.get("a.ts"), Some(&Mark::M), "{xy}");
        }
    }

    #[test]
    fn ignored_paths_have_the_same_limit() {
        let records: Vec<String> = (0..=GIT_STATUS_MAX_MARKS)
            .map(|i| format!("! build/{i}.o"))
            .collect();
        let status = parse_porcelain_v2(&output(&records), "");
        assert_eq!(status.ignored.len(), GIT_STATUS_MAX_MARKS);
        assert!(status.truncated);
    }

    /// A new `newpkg/` or an ignored `dist/` opened as the tab's folder.
    #[test]
    fn the_opened_folder_itself_can_be_untracked_or_ignored() {
        let status = parse_porcelain_v2(&output(&["? newpkg/".into()]), "newpkg/");
        assert_eq!(status.marks.get(""), Some(&Mark::U));
        let status = parse_porcelain_v2(&output(&["! dist/".into()]), "dist/");
        assert_eq!(status.ignored, [""]);
    }

    #[test]
    fn paths_with_spaces_survive() {
        let out = output(&[ordinary(".M", "my notes/read me.md")]);
        let status = parse_porcelain_v2(&out, "");
        assert_eq!(status.marks.get("my notes/read me.md"), Some(&Mark::M));
    }

    #[test]
    fn prefix_makes_paths_relative_and_drops_others() {
        let out = output(&[
            ordinary(".M", "apps/web/src/a.ts"),
            ordinary(".M", "apps/api/b.ts"),
            "! apps/web/dist/".into(),
            "? apps/api/new/".into(),
        ]);
        let status = parse_porcelain_v2(&out, "apps/web/");
        let keys: Vec<&String> = status.marks.keys().collect();
        assert_eq!(keys, ["src/a.ts"]);
        assert_eq!(status.ignored, ["dist/"]);
    }

    #[test]
    fn detached_and_initial_branches() {
        let detached = output(&[
            "# branch.oid abcdef1234567890".into(),
            "# branch.head (detached)".into(),
        ]);
        assert_eq!(
            parse_porcelain_v2(&detached, "").branch.as_deref(),
            Some("abcdef1")
        );
        let initial = output(&["# branch.oid (initial)".into(), "# branch.head main".into()]);
        assert_eq!(
            parse_porcelain_v2(&initial, "").branch.as_deref(),
            Some("main")
        );
    }

    #[test]
    fn json_shape() {
        let out = output(&["# branch.head main".into(), ordinary(".M", "a.ts")]);
        assert_eq!(
            serde_json::to_value(parse_porcelain_v2(&out, "")).unwrap(),
            serde_json::json!({
                "repo": true,
                "branch": "main",
                "marks": { "a.ts": "M" },
                "ignored": [],
                "truncated": false,
            })
        );
    }
}
