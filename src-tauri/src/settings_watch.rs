//! Watches the config folder, so hand edits of `settings.json` apply at once.
//! Reuses the file panel's watcher (debounced, non-recursive).

use std::sync::Arc;

use core_config::SettingsStore;
use core_fs::{DirWatch, LocalWatch};
use tauri::{AppHandle, Manager};

use crate::error::AppError;
use crate::events::emit_settings;
use crate::settings_apply;
use crate::state::AppState;

/// Starts watching. Dropping the result stops it.
///
/// Every change in the folder reads the file again (`state.json` changes there,
/// too); `reload` itself tells our own writes and unchanged files apart.
pub fn start(app: AppHandle, settings: Arc<SettingsStore>) -> Result<LocalWatch, AppError> {
    let dir = settings
        .path()
        .parent()
        .ok_or_else(|| AppError::internal("the settings file has no folder"))?
        .to_path_buf();
    let mut watch = LocalWatch::start(Box::new(move |_change| match settings.reload() {
        Ok(Some(snapshot)) => {
            tracing::info!(warnings = snapshot.warnings.len(), "settings file changed");
            if let Some(state) = app.try_state::<AppState>() {
                settings_apply::apply(&state, &snapshot.settings);
            }
            emit_settings(&app, &snapshot);
        }
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "couldn't read the settings file"),
    }))?;
    watch.set_dirs(&[dir])?;
    Ok(watch)
}
