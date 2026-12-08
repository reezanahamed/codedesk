//! `ssh_home` / `ssh_folders`: browsing a server for the folder picker
//! (screen 19). Frontend: `src/lib/ipc/ssh.ts`. Open folders use `fs_*`.

use std::path::Path;

use core_common::ConnectionId;
use serde::Serialize;
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// The folders in a server folder.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFolders {
    /// Canonical path of the folder.
    path: String,
    /// Names of the folders in it, sorted like the file panel.
    folders: Vec<String>,
}

/// Server paths travel as text: a name that isn't UTF-8 can't be opened by the UI.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The user's home folder on the server of `connection_id`.
#[tauri::command]
pub async fn ssh_home(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<String, AppError> {
    let runtime = tauri::async_runtime::handle().inner().clone();
    let files = state.connections.files(connection_id, runtime);
    run_blocking(move || Ok(text(&files.home()?))).await
}

/// The folders in `path` on the server of `connection_id` (for the picker).
#[tauri::command]
pub async fn ssh_folders(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
    path: String,
) -> Result<ServerFolders, AppError> {
    let runtime = tauri::async_runtime::handle().inner().clone();
    let files = state.connections.files(connection_id, runtime);
    run_blocking(move || {
        let (path, folders) = files.folders(Path::new(&path))?;
        Ok(ServerFolders {
            path: text(&path),
            folders,
        })
    })
    .await
}
