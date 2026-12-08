//! Git status for the file panel's marks (Phase 04): `M`/`A`/`D`/`U`, ignored
//! paths and the current branch. v1 is status only; diff is v2 (decision #34).
//!
//! Local status runs the `git` program; servers (Phase 10) run the same
//! `--porcelain=v2` command over SSH and share [`parse_porcelain_v2`].

mod args;
mod command;
mod error;
mod local;
mod refresher;
mod status;

pub use args::{
    GIT_ENV, GIT_FIRST_ARGS, INHERITED_GIT_VARS, REPO_ARGS, SMALL_OUTPUT_BYTES, STATUS_ARGS,
    parse_repo_info,
};
pub use command::run_git;
pub use error::GitError;
pub use local::{GitStatusProvider, LocalGit, PathLook, RepoInfo, current_git_dir_by};
pub use refresher::{GitRefresher, StatusCallback};
pub use status::{GitStatus, Mark, parse_porcelain_v2};
