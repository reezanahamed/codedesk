//! Runs git with a time limit and an output limit.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use core_common::{ProcessOutput, run_limited};

use crate::args::{GIT_ENV, GIT_FIRST_ARGS, INHERITED_GIT_VARS};
use crate::error::GitError;

/// Runs `git <args>` in `dir`, with [`GIT_FIRST_ARGS`] and [`GIT_ENV`]: never
/// writes to the repo on its own and never asks for input.
///
/// # Errors
/// [`GitError::Io`] if git can't start (e.g. not installed), [`GitError::Timeout`].
pub fn run_git(
    dir: &Path,
    args: &[&str],
    timeout: Duration,
    max_bytes: usize,
) -> Result<ProcessOutput, GitError> {
    let mut command = Command::new("git");
    command
        .args(GIT_FIRST_ARGS)
        .args(args)
        .current_dir(dir)
        .envs(GIT_ENV.iter().copied());
    for name in INHERITED_GIT_VARS {
        command.env_remove(name);
    }
    Ok(run_limited(&mut command, timeout, max_bytes)?)
}
