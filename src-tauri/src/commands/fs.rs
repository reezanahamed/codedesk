//! `fs_*` commands: the file panel's folders and the viewer's files. Frontend: `src/lib/ipc/fs.ts`.
//!
//! Every path is `location` + `root` (a folder opened with `fs_watch`) + a
//! `/`-separated path relative to it; all are validated in Rust (tech-spec §7),
//! a server path on the server. Blocking file work runs on a blocking thread,
//! never on the main thread.

use std::path::PathBuf;
use std::sync::Arc;

use core_common::{Location, WatchId};
use core_fs::{DirListing, FileRead, FileVersion, FsError, ReadMode};
use tauri::State;
use tauri::ipc::Response;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;
use crate::watches::{OpenedWatch, WatchRegistry};

fn registry(state: &State<'_, AppState>) -> Arc<WatchRegistry> {
    Arc::clone(&state.watches)
}

/// Only this computer's files can be shown in its file manager or other apps.
fn local_only(location: Location) -> Result<(), AppError> {
    if location.is_local() {
        Ok(())
    } else {
        Err(FsError::NotLocal.into())
    }
}

/// Result of `fs_watch`: the watch and the folder's first listing, in one answer.
/// The page is busy building the new tab when the watch is ready; a second call
/// for the listing would wait for that a second time (12.15d).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchStarted {
    #[serde(flatten)]
    watch: OpenedWatch,
    /// The root's entries; `None` if they couldn't be read: the page asks again
    /// with `fs_list_dir` and shows why.
    listing: Option<DirListing>,
}

/// Opens a folder for the file panel: watches it (`fs://changed`), keeps its git
/// status fresh (`git://status`) and lists it. Close with `fs_unwatch`.
#[tauri::command]
pub async fn fs_watch(
    state: State<'_, AppState>,
    location: Location,
    root: String,
) -> Result<WatchStarted, AppError> {
    let watches = registry(&state);
    run_blocking(move || {
        let watch = watches.open(location, &PathBuf::from(root))?;
        let listing = watches
            .resolve(location, &watch.root, "")
            .and_then(|dir| dir.fs.list_dir(&dir.root, &dir.path))
            .inspect_err(|error| tracing::debug!(%error, "couldn't list the opened folder"))
            .ok();
        Ok(WatchStarted { watch, listing })
    })
    .await
}

/// The folders shown expanded (relative to the root): they are watched too.
#[tauri::command]
pub async fn fs_watch_dirs(
    state: State<'_, AppState>,
    watch_id: WatchId,
    dirs: Vec<String>,
) -> Result<(), AppError> {
    let watches = registry(&state);
    run_blocking(move || Ok(watches.set_dirs(watch_id, &dirs)?)).await
}

/// Stops a watch (no tab shows its folder any more).
#[tauri::command]
pub async fn fs_unwatch(state: State<'_, AppState>, watch_id: WatchId) -> Result<(), AppError> {
    let watches = registry(&state);
    run_blocking(move || {
        watches.close(watch_id);
        Ok(())
    })
    .await
}

/// Entries of `path` inside the open folder `root`, sorted for the panel.
#[tauri::command]
pub async fn fs_list_dir(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
) -> Result<DirListing, AppError> {
    let watches = registry(&state);
    run_blocking(move || {
        let dir = watches.resolve(location, &root, &path)?;
        Ok(dir.fs.list_dir(&dir.root, &dir.path)?)
    })
    .await
}

/// Shows `path` (inside the open folder `root`) in the system file manager.
/// Only for this computer (`fs_not_local`).
#[tauri::command]
pub async fn fs_reveal(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
) -> Result<(), AppError> {
    local_only(location)?;
    let watches = registry(&state);
    run_blocking(move || {
        let target = watches.resolve(location, &root, &path)?.path;
        tauri_plugin_opener::reveal_item_in_dir(target)
            .map_err(|error| AppError::internal(format!("couldn't open the file manager: {error}")))
    })
    .await
}

/// Content of the file `path` for the viewer. `known` = the version already
/// shown: if the file still has it, `content` is `null` and nothing is sent.
#[tauri::command]
pub async fn fs_read_file(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
    mode: ReadMode,
    known: Option<FileVersion>,
) -> Result<FileRead, AppError> {
    let watches = registry(&state);
    run_blocking(move || {
        let file = watches.resolve(location, &root, &path)?;
        Ok(file.fs.read_file(&file.path, mode, known)?)
    })
    .await
}

/// Bytes of the image `path`, sent raw (an `ArrayBuffer` in the UI). Chosen over
/// the asset protocol: that one would need a file scope for the whole disk.
#[tauri::command]
pub async fn fs_read_image(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
) -> Result<Response, AppError> {
    let watches = registry(&state);
    run_blocking(move || {
        let file = watches.resolve(location, &root, &path)?;
        Ok(Response::new(file.fs.read_image(&file.path)?))
    })
    .await
}

/// Opens `path` with the system's default app for it. Only for this computer.
#[tauri::command]
pub async fn fs_open_external(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
) -> Result<(), AppError> {
    local_only(location)?;
    let watches = registry(&state);
    run_blocking(move || {
        let target = watches.resolve(location, &root, &path)?.path;
        tauri_plugin_opener::open_path(target, None::<&str>)
            .map_err(|error| AppError::internal(format!("couldn't open the file: {error}")))
    })
    .await
}

/// Which of these printed paths (terminal output) are files inside `root`:
/// their relative path, or `null`. Used to make paths clickable.
#[tauri::command]
pub async fn fs_find_files(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    paths: Vec<String>,
) -> Result<Vec<Option<String>>, AppError> {
    let watches = registry(&state);
    run_blocking(move || Ok(watches.find_files(location, &root, &paths)?)).await
}

#[cfg(test)]
mod tests {
    use core_fs::{EntryKind, FsEntry};

    use super::*;

    /// The page reads the watch's fields and the listing from one object.
    #[test]
    fn the_watch_answer_carries_the_listing() {
        let started = WatchStarted {
            watch: OpenedWatch {
                watch_id: WatchId::new(),
                root: "/r".into(),
                watch_error: None,
            },
            listing: Some(DirListing {
                entries: vec![FsEntry {
                    name: "src".into(),
                    kind: EntryKind::Dir,
                    symlink: false,
                }],
                truncated: false,
            }),
        };
        let json = serde_json::to_value(&started).unwrap();
        assert_eq!(json["root"], "/r");
        assert!(json["watchId"].is_string());
        assert_eq!(json["listing"]["entries"][0]["name"], "src");
        let failed = WatchStarted {
            listing: None,
            ..started
        };
        assert!(serde_json::to_value(&failed).unwrap()["listing"].is_null());
    }
}
