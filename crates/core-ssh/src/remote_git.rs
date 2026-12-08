//! Git status of a server folder (Phase 10): the same git commands as on this
//! computer (core-git), run through the connection, read by the same parser.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_common::limits::{GIT_STATUS_MAX_OUTPUT_BYTES, GIT_STATUS_TIMEOUT};
use core_fs::{FileSystem, FsError};
use core_git::{
    GIT_ENV, GIT_FIRST_ARGS, GitError, GitStatus, GitStatusProvider, INHERITED_GIT_VARS, PathLook,
    REPO_ARGS, RepoInfo, SMALL_OUTPUT_BYTES, STATUS_ARGS, current_git_dir_by, parse_porcelain_v2,
    parse_repo_info,
};
use tokio::runtime::Handle;

use crate::connection::Connection;
use crate::exec::{RawOutput, error_reason, quote};
use crate::sftp_fs::SftpFs;

/// Exit code of the script when the folder can't be entered.
const NO_FOLDER: u32 = 1;

/// [`GitStatusProvider`] for one server. Waits with `block_on`: call it on a
/// blocking thread, like [`SftpFs`].
pub struct RemoteGit {
    connection: Arc<Connection>,
    files: Arc<SftpFs>,
    runtime: Handle,
}

impl fmt::Debug for RemoteGit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteGit").finish_non_exhaustive()
    }
}

impl RemoteGit {
    /// Git through `connection`; `files` looks for `.git` folders without running git.
    #[must_use]
    pub fn new(connection: Arc<Connection>, files: Arc<SftpFs>, runtime: Handle) -> Self {
        Self {
            connection,
            files,
            runtime,
        }
    }

    fn git(&self, dir: &Path, args: &[&str], max_bytes: usize) -> Result<RawOutput, GitError> {
        let script = git_script(dir, args).ok_or_else(|| GitError::Failed {
            message: "the folder's name isn't UTF-8".into(),
        })?;
        let run = self
            .connection
            .run_limited(&script, GIT_STATUS_TIMEOUT, max_bytes);
        let output = self.runtime.block_on(run);
        output.map_err(|error| GitError::Io(io::Error::other(error.to_string())))
    }

    fn look(&self, path: &Path) -> PathLook {
        match self.files.open_root(path) {
            Ok(canonical) => PathLook::Dir(canonical),
            Err(FsError::NotFound) => PathLook::Missing,
            Err(FsError::NotAFolder) => PathLook::Other,
            Err(_) => PathLook::Unknown,
        }
    }
}

impl GitStatusProvider for RemoteGit {
    fn repo(&self, dir: &Path) -> Result<Option<RepoInfo>, GitError> {
        let output = self.git(dir, REPO_ARGS, SMALL_OUTPUT_BYTES)?;
        // Not a repo, no git (127), folder gone: no marks, like on this computer.
        if output.status != Some(0) {
            return Ok(None);
        }
        Ok(parse_repo_info(&output.stdout))
    }

    fn status(&self, dir: &Path) -> Result<GitStatus, GitError> {
        let Some(repo) = self.repo(dir)? else {
            return Ok(GitStatus::not_a_repo());
        };
        let output = self.git(dir, STATUS_ARGS, GIT_STATUS_MAX_OUTPUT_BYTES)?;
        if !output.truncated && output.status != Some(0) {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let line = error_reason(&stderr);
            return Err(GitError::Failed {
                message: line.unwrap_or("git failed").to_owned(),
            });
        }
        let mut status = parse_porcelain_v2(&output.stdout, &repo.prefix);
        status.truncated |= output.truncated;
        Ok(status)
    }

    fn current_git_dir(&self, root: &Path, known: Option<&Path>) -> Option<PathBuf> {
        current_git_dir_by(self, root, known, |path| self.look(path))
    }
}

/// `git <args>` in `dir` for `sh`, set up like `core_git::run_git` does it here.
fn git_script(dir: &Path, args: &[&str]) -> Option<String> {
    let dir = dir.to_str()?;
    let env: Vec<String> = GIT_ENV
        .iter()
        .map(|(name, value)| format!("{name}={}", quote(value)))
        .collect();
    let words: Vec<String> = GIT_FIRST_ARGS
        .iter()
        .chain(args)
        .map(|arg| quote(arg))
        .collect();
    Some(format!(
        "cd {} || exit {NO_FOLDER}\nunset {}\n{} exec git {}",
        quote(dir),
        INHERITED_GIT_VARS.join(" "),
        env.join(" "),
        words.join(" ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_quotes_the_folder_and_clears_git_variables() {
        let script = git_script(Path::new("/srv/it's here"), &["status", "--", "."]).unwrap();
        assert_eq!(
            script,
            "cd '/srv/it'\\''s here' || exit 1\nunset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE\n\
             GIT_OPTIONAL_LOCKS='0' GIT_TERMINAL_PROMPT='0' exec git '--no-optional-locks' '-c' 'core.fsmonitor=false' \
             'status' '--' '.'"
        );
    }
}
