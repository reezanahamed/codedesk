//! The git commands the app runs, shared by this computer and servers, so both
//! give exactly the same answer (decision #92).

use std::path::PathBuf;

use crate::local::RepoInfo;

/// Before every command: never write to the repo on its own (optional locks
/// off, so `git status` doesn't refresh the index — that would also wake our
/// own watcher in a loop), and never run a program the repo's own config names
/// (`core.fsmonitor`): opening a folder must not run code from it (12.18,
/// decision #242).
pub const GIT_FIRST_ARGS: &[&str] = &["--no-optional-locks", "-c", "core.fsmonitor=false"];

/// Environment for every command: no optional locks, never ask for input.
pub const GIT_ENV: &[(&str, &str)] = &[("GIT_OPTIONAL_LOCKS", "0"), ("GIT_TERMINAL_PROMPT", "0")];

/// Variables that would point git at another repo than the folder we ask about.
pub const INHERITED_GIT_VARS: &[&str] = &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];

/// Asks which repo a folder belongs to; the answer is read by [`parse_repo_info`].
pub const REPO_ARGS: &[&str] = &[
    "rev-parse",
    "--is-inside-work-tree",
    "--absolute-git-dir",
    "--show-prefix",
];

/// Status of the folder and everything below it, for [`crate::parse_porcelain_v2`].
pub const STATUS_ARGS: &[&str] = &[
    "status",
    "--porcelain=v2",
    "--branch",
    "-z",
    // Untracked folders as one entry (fast with big untracked trees).
    "--untracked-files=normal",
    // Ignored folders as one entry, not every file inside.
    "--ignored=traditional",
    "--",
    ".",
];

/// Small answers (`rev-parse`) never need more than this.
pub const SMALL_OUTPUT_BYTES: usize = 64 * 1024;

/// The repo from what a successful [`REPO_ARGS`] printed; `None` outside a work tree.
#[must_use]
pub fn parse_repo_info(stdout: &[u8]) -> Option<RepoInfo> {
    let text = String::from_utf8_lossy(stdout);
    let mut lines = text.lines();
    if lines.next() != Some("true") {
        return None;
    }
    let git_dir = lines.next()?;
    let prefix = lines.next().unwrap_or_default().to_owned();
    Some(RepoInfo {
        git_dir: PathBuf::from(git_dir),
        prefix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_info_is_read() {
        let info = parse_repo_info(b"true\n/r/.git\nsrc/\n").unwrap();
        assert_eq!(info.git_dir, PathBuf::from("/r/.git"));
        assert_eq!(info.prefix, "src/");
        let root = parse_repo_info(b"true\n/r/.git\n\n").unwrap();
        assert_eq!(root.prefix, "");
        assert_eq!(parse_repo_info(b"false\n"), None);
        assert_eq!(parse_repo_info(b""), None);
    }
}
