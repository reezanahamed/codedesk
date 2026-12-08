//! `settings_*` commands: the user's settings (`settings.json`).
//! Frontend: `src/lib/ipc/settings.ts`.

use core_config::SettingsSnapshot;
use core_config::settings::SettingsChoices;
use serde_json::Value;
use std::sync::Arc;
use tauri::{AppHandle, State};

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::events::emit_settings;
use crate::settings_apply;
use crate::state::AppState;

/// The settings, the file's problems and its path.
#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<SettingsSnapshot, AppError> {
    let settings = Arc::clone(&state.settings);
    run_blocking(move || Ok(settings.snapshot())).await
}

/// Changes one setting (`key` = `section.key`, as in the file) and saves the file.
/// Every listener gets the new settings through `settings://changed`.
#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    value: Value,
) -> Result<SettingsSnapshot, AppError> {
    let saving = state.saves.start();
    let settings = Arc::clone(&state.settings);
    let saved = run_blocking(move || {
        let _saving = saving;
        Ok(settings.set(&key, value)?)
    })
    .await;
    // Also when the file couldn't be written: the store uses the new value, so
    // the app must follow it (review v0.6.0 #7). An invalid value changed nothing.
    let snapshot = state.settings.snapshot();
    settings_apply::apply(&state, &snapshot.settings);
    emit_settings(&app, &snapshot);
    saved
}

/// Installed monospace fonts and shells, and the login shell, for the Selects.
#[tauri::command]
pub async fn settings_choices() -> Result<SettingsChoices, AppError> {
    run_blocking(|| Ok(core_config::settings::settings_choices())).await
}

/// Opens `settings.json` in a text editor (not a browser that shows it read-only).
#[tauri::command]
pub async fn settings_open_file(state: State<'_, AppState>) -> Result<(), AppError> {
    let settings = state.settings.clone();
    run_blocking(move || {
        settings.ensure_file()?;
        crate::text_editor::open_text_file(settings.path())
            .map_err(|error| AppError::internal(format!("couldn't open the file: {error}")))
    })
    .await
}
