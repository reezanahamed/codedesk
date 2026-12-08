//! `folders_*` commands: recent folders and the last folder (workflow 01,
//! decision #30), recent server folders (decision #198). Frontend: `src/lib/ipc/folders.ts`.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use core_common::{HostId, unix_ms};
use core_config::{FolderHistory, RecentFolder, RecentServerFolder, ServerFolderHistory};
use serde::Serialize;
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// Result of [`folders_open`].
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedFolder {
    /// Canonical path of the opened folder (use this for the tab).
    pub path: String,
    /// The recent folders list after the update (newest first).
    pub recent: Vec<RecentFolder>,
}

/// Recent folders that still exist, newest first.
#[tauri::command]
pub async fn folders_recent(state: State<'_, AppState>) -> Result<Vec<RecentFolder>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(FolderHistory::new(&config).recent()?)).await
}

/// A tab is opening in `path`: check it is a folder, make it the newest recent
/// folder and the last folder.
#[tauri::command]
pub async fn folders_open(
    state: State<'_, AppState>,
    path: String,
) -> Result<OpenedFolder, AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    run_blocking(move || {
        let _saving = saving;
        let now_ms = unix_ms(SystemTime::now());
        let (path, recent) = FolderHistory::new(&config).open(Path::new(&path), now_ms)?;
        Ok(OpenedFolder { path, recent })
    })
    .await
}

/// The last folder, if it still exists (opened on the next start).
#[tauri::command]
pub async fn folders_last(state: State<'_, AppState>) -> Result<Option<String>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(FolderHistory::new(&config).last()?)).await
}

/// The user switched to a tab in `path`.
#[tauri::command]
pub async fn folders_set_last(state: State<'_, AppState>, path: String) -> Result<(), AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    run_blocking(move || {
        let _saving = saving;
        Ok(FolderHistory::new(&config).set_last(Path::new(&path))?)
    })
    .await
}

/// Recent folders on servers, all servers, newest first (decision #198).
#[tauri::command]
pub async fn folders_recent_servers(
    state: State<'_, AppState>,
) -> Result<Vec<RecentServerFolder>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(ServerFolderHistory::new(&config).recent()?)).await
}

/// A server tab is opening in `path` (canonical, from `ssh_folders`) on
/// `host_id`: it becomes the newest recent server folder. Returns the new list.
#[tauri::command]
pub async fn folders_open_server(
    state: State<'_, AppState>,
    host_id: HostId,
    path: String,
) -> Result<Vec<RecentServerFolder>, AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    run_blocking(move || {
        let _saving = saving;
        let now_ms = unix_ms(SystemTime::now());
        Ok(ServerFolderHistory::new(&config).open(host_id, path, now_ms)?)
    })
    .await
}
