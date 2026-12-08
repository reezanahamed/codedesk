//! `update_*` commands: new versions from the GitHub releases (13.7, decision #260).
//! `update_check` asks the endpoint of `tauri.conf.json` and downloads a newer
//! version in the background; `update_install` installs it (a .deb / .rpm asks for
//! the user's password through the system) and restarts the app.
//! Frontend: `ipc/update.ts`.

use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

use super::run_blocking;
use crate::error::AppError;

/// Code of every updater error (no network, bad signature, install refused, …).
pub const UPDATE_ERROR_CODE: &str = "update";

/// E2E builds only: another `latest.json` (a local test server) and the public
/// key of the throwaway key that signed it.
#[cfg(feature = "e2e")]
const TEST_ENDPOINT_ENV: &str = "CODEDESK_TEST_UPDATE_ENDPOINT";
#[cfg(feature = "e2e")]
const TEST_PUBKEY_ENV: &str = "CODEDESK_TEST_UPDATE_PUBKEY";

/// The downloaded update, waiting for "Restart now".
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<(Update, Vec<u8>)>>);

/// A newer version, already downloaded.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReady {
    pub version: String,
    /// Release notes from `latest.json`, if any.
    pub notes: Option<String>,
}

/// `None`: this is the newest version. Downloads a newer one before it answers.
/// Failures (offline, …) are logged here: the app doesn't show them.
#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateReady>, AppError> {
    check_and_download(&app, &pending)
        .await
        .inspect_err(|error| tracing::warn!(%error, "update check failed"))
}

async fn check_and_download(
    app: &AppHandle,
    pending: &PendingUpdate,
) -> Result<Option<UpdateReady>, AppError> {
    if !installed_from_package() && !test_endpoint_set() {
        return Ok(None);
    }
    let Some(update) = updater(app)?.check().await.map_err(update_error)? else {
        return Ok(None);
    };
    tracing::info!(version = %update.version, "update found, downloading");
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(update_error)?;
    let ready = UpdateReady {
        version: update.version.clone(),
        notes: update.body.clone(),
    };
    *pending.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((update, bytes));
    Ok(Some(ready))
}

/// Installs the downloaded update and restarts the app with it.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<(), AppError> {
    if !installed_from_package() {
        return Err(update_error(NOT_A_PACKAGE));
    }
    let taken = pending
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some((update, bytes)) = taken else {
        return Err(no_update_ready());
    };
    let version = update.version.clone();
    // Waits for the password prompt of a .deb / .rpm: not on the async runtime.
    run_blocking(move || update.install(bytes).map_err(update_error)).await?;
    tracing::info!(%version, "update installed, restarting");
    app.restart()
}

/// A copy built from source has no bundle type. The plugin would then write the
/// download over the program file (its AppImage way): such copies don't update.
fn installed_from_package() -> bool {
    tauri::utils::platform::bundle_type().is_some()
}

/// Shown when `update_install` runs in a copy not installed from a package.
const NOT_A_PACKAGE: &str =
    "This copy of CodeDesk wasn't installed from a package. Update it the way you installed it.";

#[cfg(feature = "e2e")]
fn test_endpoint_set() -> bool {
    std::env::var_os(TEST_ENDPOINT_ENV).is_some()
}

#[cfg(not(feature = "e2e"))]
fn test_endpoint_set() -> bool {
    false
}

fn updater(app: &AppHandle) -> Result<Updater, AppError> {
    let builder = app.updater_builder();
    // E2E: a local server with `latest.json` signed by a throwaway test key.
    #[cfg(feature = "e2e")]
    let builder = match (
        std::env::var(TEST_ENDPOINT_ENV),
        std::env::var(TEST_PUBKEY_ENV),
    ) {
        (Ok(url), Ok(pubkey)) => {
            let url = url.parse::<tauri::Url>().map_err(update_error)?;
            builder
                .endpoints(vec![url])
                .map_err(update_error)?
                .pubkey(pubkey)
        }
        _ => builder,
    };
    builder.build().map_err(update_error)
}

fn update_error(error: impl std::fmt::Display) -> AppError {
    AppError {
        code: UPDATE_ERROR_CODE.to_owned(),
        message: error.to_string(),
    }
}

fn no_update_ready() -> AppError {
    update_error("No update has been downloaded yet")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_have_the_update_code() {
        let error = no_update_ready();
        assert_eq!(error.code, "update");
        assert_eq!(error.message, "No update has been downloaded yet");
    }

    #[test]
    fn a_test_build_is_not_a_package_so_it_never_installs() {
        assert!(!installed_from_package());
    }

    #[test]
    fn ready_is_sent_in_camel_case() {
        let ready = UpdateReady {
            version: "1.0.0".into(),
            notes: None,
        };
        let json = serde_json::to_value(ready).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "version": "1.0.0", "notes": null })
        );
    }
}
