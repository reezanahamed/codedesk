//! `app_*` commands: information about the app itself.

use crate::error::AppError;

/// The app version from `Cargo.toml` (e.g. `"0.1.0"`). Frontend: `ipc/app.ts`.
#[tauri::command]
pub fn app_version(app: tauri::AppHandle) -> Result<String, AppError> {
    Ok(app.package_info().version.to_string())
}

/// The user's home folder, so the UI can show paths as `~/projects/shop`.
#[tauri::command]
pub fn app_home_dir(app: tauri::AppHandle) -> Result<String, AppError> {
    use tauri::Manager;
    let home = app
        .path()
        .home_dir()
        .map_err(|error| AppError::internal(error.to_string()))?;
    Ok(home.to_string_lossy().into_owned())
}
