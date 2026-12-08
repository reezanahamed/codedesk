//! Logging with `tracing`: a daily log file in the app's log folder, plus the
//! terminal in debug builds. Never log secrets or file contents.

use std::path::Path;

use core_common::limits::LOG_FILES_KEPT;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

/// Log file names look like `codedesk.2026-12-01.log`.
const LOG_FILE_PREFIX: &str = "codedesk";
const LOG_FILE_SUFFIX: &str = "log";
/// Used when `RUST_LOG` is not set.
const DEFAULT_FILTER: &str = "info";

/// Keeps the background log writer alive. Must live as long as the app
/// (it is stored with `app.manage`); dropping it flushes and stops file logging.
/// Empty when there is no log file.
pub struct LogGuard(#[allow(dead_code)] Option<WorkerGuard>);

/// Starts logging into `log_dir` (created if missing). If that folder can't be used,
/// the app runs without a log file.
pub fn init(log_dir: &Path) -> Result<LogGuard, Box<dyn std::error::Error>> {
    let file = match log_file(log_dir) {
        Ok(appender) => Some(tracing_appender::non_blocking(appender)),
        Err(error) => {
            eprintln!("CodeDesk runs without a log file: {error}");
            None
        }
    };
    let (file_writer, guard) = file.unzip();

    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let file_layer = file_writer.map(|writer| fmt::layer().with_ansi(false).with_writer(writer));
    // Terminal output only while developing.
    let stdout_layer = cfg!(debug_assertions).then(fmt::layer);

    tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stdout_layer)
        .try_init()?;
    log_panics();
    Ok(LogGuard(guard))
}

/// A panic also goes into the log file (by default it only reaches stderr, which
/// nobody sees in an installed app). The thread that panicked ends; the app and
/// the other terminals go on (no `panic = "abort"`), 12.20.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(%info, "panic");
        default(info);
    }));
}

fn log_file(log_dir: &Path) -> Result<RollingFileAppender, Box<dyn std::error::Error>> {
    // Logs may hold paths and server names: only the user may read them (12.18).
    core_common::make_private_dir(log_dir)?;
    Ok(RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix(LOG_FILE_SUFFIX)
        .max_log_files(LOG_FILES_KEPT)
        .build(log_dir)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_after_the_hook_is_set_is_caught_like_before() {
        log_panics();
        let result = std::panic::catch_unwind(|| panic!("a test panic"));
        assert!(result.is_err());
    }

    #[test]
    fn a_log_folder_that_cannot_be_used_does_not_stop_the_app() {
        // A file where the folder should be (works for root too).
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(init(&file.path().join("logs")).is_ok());
    }
}
