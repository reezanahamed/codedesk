//! Git status on this computer, through the `git` program.

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::time::Duration;

use core_common::limits::{GIT_STATUS_MAX_OUTPUT_BYTES, GIT_STATUS_TIMEOUT};

use crate::args::{REPO_ARGS, SMALL_OUTPUT_BYTES, STATUS_ARGS, parse_repo_info};
use crate::command::run_git;
use crate::error::GitError;
use crate::status::{GitStatus, parse_porcelain_v2};

/// Where a folder's repository is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    /// Absolute path of the repo's git folder (`.git`, or elsewhere for worktrees).
    /// Watched so commits, staging and branch switches refresh the marks.
    pub git_dir: PathBuf,
    /// The folder relative to the repo root, `/`-separated with a trailing `/`
    /// (`""` at the root).
    pub prefix: String,
}

/// Gives git status for a folder (this computer, or a server over SSH).
pub trait GitStatusProvider: Send + Sync + Debug {
    /// The repo `dir` belongs to, or `None` if it isn't in a git work tree (or
    /// git isn't installed).
    ///
    /// # Errors
    /// [`GitError::Timeout`] and other failures to run git.
    fn repo(&self, dir: &Path) -> Result<Option<RepoInfo>, GitError>;

    /// Marks, ignored paths and branch for `dir` and everything below it.
    ///
    /// # Errors
    /// [`GitError::Timeout`], [`GitError::Failed`]…
    fn status(&self, dir: &Path) -> Result<GitStatus, GitError>;

    /// The git folder to watch for `root` now; `known` is the one found before.
    /// Cheap enough for every file change: runs git only when the files can't
    /// tell. `root` must be canonical.
    fn current_git_dir(&self, root: &Path, known: Option<&Path>) -> Option<PathBuf>;
}

/// What a path is, for [`current_git_dir_by`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathLook {
    /// Nothing there.
    Missing,
    /// A folder; its canonical path.
    Dir(PathBuf),
    /// Something else (`.git` is a file in worktrees and submodules).
    Other,
    /// Couldn't look (a server not reachable): keep what was known.
    Unknown,
}

/// Name of a repo's git folder (a file in worktrees and submodules).
const GIT_DIR_NAME: &str = ".git";

/// [`GitStatusProvider::current_git_dir`] for any file system: `look` says
/// what a path is there.
pub fn current_git_dir_by(
    git: &dyn GitStatusProvider,
    root: &Path,
    known: Option<&Path>,
    look: impl Fn(&Path) -> PathLook,
) -> Option<PathBuf> {
    let own = look(&root.join(GIT_DIR_NAME));
    match own {
        PathLook::Dir(own) => return Some(own),
        PathLook::Unknown => return known.map(Path::to_path_buf),
        PathLook::Missing | PathLook::Other => {}
    }
    match known {
        // A worktree, or a repo above `root`.
        Some(known) => match look(known) {
            PathLook::Dir(_) | PathLook::Unknown => return Some(known.to_path_buf()),
            PathLook::Missing | PathLook::Other => {}
        },
        None if own == PathLook::Missing => return None,
        None => {}
    }
    match git.repo(root) {
        Ok(repo) => repo.map(|repo| repo.git_dir),
        Err(error) => {
            tracing::warn!(%error, "couldn't check the folder's git repo");
            None
        }
    }
}

/// What a path is on this computer.
fn look_local(path: &Path) -> PathLook {
    if path.is_dir() {
        path.canonicalize().map_or(PathLook::Missing, PathLook::Dir)
    } else if path.exists() {
        PathLook::Other
    } else {
        PathLook::Missing
    }
}

/// Uses the `git` program found in `PATH`.
///
/// Decision: the CLI, not gix — the same `--porcelain=v2` parser then serves
/// servers over SSH (Phase 10), the output is exactly what the user's git says
/// (config, global excludes, fsmonitor), and the app stays smaller.
#[derive(Debug, Clone)]
pub struct LocalGit {
    timeout: Duration,
}

impl Default for LocalGit {
    fn default() -> Self {
        Self {
            timeout: GIT_STATUS_TIMEOUT,
        }
    }
}

impl GitStatusProvider for LocalGit {
    fn repo(&self, dir: &Path) -> Result<Option<RepoInfo>, GitError> {
        let output = match run_git(dir, REPO_ARGS, self.timeout, SMALL_OUTPUT_BYTES) {
            Ok(output) => output,
            // git not installed: same as "not a repo" (no marks).
            Err(GitError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        if !output.success {
            return Ok(None);
        }
        Ok(parse_repo_info(&output.stdout))
    }

    fn status(&self, dir: &Path) -> Result<GitStatus, GitError> {
        let Some(repo) = self.repo(dir)? else {
            return Ok(GitStatus::not_a_repo());
        };
        let output = run_git(dir, STATUS_ARGS, self.timeout, GIT_STATUS_MAX_OUTPUT_BYTES)?;
        if !output.success {
            return Err(GitError::Failed {
                message: output.error_line,
            });
        }
        let mut status = parse_porcelain_v2(&output.stdout, &repo.prefix);
        status.truncated |= output.truncated;
        Ok(status)
    }

    fn current_git_dir(&self, root: &Path, known: Option<&Path>) -> Option<PathBuf> {
        current_git_dir_by(self, root, known, look_local)
    }
}

impl LocalGit {
    /// A provider with a custom time limit (tests).
    #[must_use]
    pub fn with_timeout(timeout: Duration) -> Self {
        Self { timeout }
    }
}
