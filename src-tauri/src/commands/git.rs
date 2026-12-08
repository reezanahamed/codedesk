//! `git_*` commands. Frontend: `src/lib/ipc/git.ts`. Updates after file changes
//! arrive as `git://status` events; this command is for "now" (first load,
//! window focus, Refresh).

use std::sync::Arc;

use core_common::Location;
use core_git::GitStatus;
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// Marks, ignored paths and branch for the open folder `root` at `location`
/// (validated like fs paths). Not a repo / no git → `repo: false`, not an error.
#[tauri::command]
pub async fn git_status(
    state: State<'_, AppState>,
    location: Location,
    root: String,
) -> Result<GitStatus, AppError> {
    let watches = Arc::clone(&state.watches);
    run_blocking(move || watches.git_status(location, &root)).await
}
