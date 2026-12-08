//! Tauri commands, one module per domain (`agents`, `app`, `config`, `folders`, `pty`,
//! `fs`, `git`, `settings`, `ssh`, `ssh_files`, `update`, `usage`).
//! Names follow `domain_action` (tech-spec §4).

pub mod agents;
pub mod app;
pub mod config;
pub mod folders;
pub mod fs;
pub mod git;
pub mod pty;
pub mod settings;
pub mod ssh;
pub mod ssh_files;
pub mod update;
pub mod usage;

use crate::error::AppError;

/// Runs blocking work (file system, git) on a blocking thread, off the async
/// runtime and the main thread.
pub(crate) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(error.to_string()))?
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// They don't touch files.
    const QUICK: &[&str] = &["app_version", "app_home_dir"];

    /// Tauri runs commands that aren't `async` on the main thread: a slow disk or a
    /// dead network drive would freeze the window.
    #[test]
    fn commands_do_not_run_on_the_main_thread() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
        let mut checked = 0;
        for file in std::fs::read_dir(dir).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for command in text.split("#[tauri::command]\n").skip(1) {
                let line = command.lines().next().unwrap();
                let quick = QUICK
                    .iter()
                    .any(|name| line.starts_with(&format!("pub fn {name}(")));
                assert!(quick || line.starts_with("pub async fn "), "{line}");
                checked += 1;
            }
        }
        assert!(checked > QUICK.len());
    }
}
