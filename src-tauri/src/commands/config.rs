//! `config_*` commands: read and write app state (layout now; more in Phase 11).
//! Frontend: `src/lib/ipc/config.ts`.

use serde_json::Value;
use std::sync::Arc;
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// The stored value for `key`, or `null` if nothing is stored yet.
#[tauri::command]
pub async fn config_get(
    state: State<'_, AppState>,
    key: String,
) -> Result<Option<Value>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(config.get(&key)?)).await
}

/// Stores `value` under `key` and saves the state file.
#[tauri::command]
pub async fn config_set(
    state: State<'_, AppState>,
    key: String,
    value: Value,
) -> Result<(), AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    run_blocking(move || {
        let _saving = saving;
        Ok(config.set(&key, value)?)
    })
    .await
}
