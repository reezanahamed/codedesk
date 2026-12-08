//! Tauri glue: registers commands, state and logging. Logic lives in `crates/core-*`.

mod commands;
mod error;
mod events;
pub mod helper_binaries;
mod logging;
mod notifications;
mod old_name;
mod pending;
mod settings_apply;
mod settings_watch;
mod ssh;
mod state;
mod text_editor;
mod watches;
mod window_state;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use core_agents::{AgentService, Moment, registry};
use core_common::limits::{
    AGENT_TICK_INTERVAL, PTY_FOREGROUND_POLL_INTERVAL, PTY_SHUTDOWN_TIMEOUT,
    SESSION_INFO_POLL_INTERVAL, STATE_SAVE_TIMEOUT, USAGE_POLL_INTERVAL,
};
use core_common::{SessionId, Ticker};
use core_pty::ForegroundMonitor;
use core_usage::{ClaudeBridge, CodexUsage, SessionInfoService, Terminal, UsageService};
use tauri::webview::PageLoadEvent;
use tauri::{App, AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::events::{PTY_FOREGROUND_EVENT, PtyForegroundPayload};

pub use error::AppError;
pub use state::AppState;

/// Folder for things other programs use, inside the user's data folder. Unlike the
/// app's own data folder its path is part of Claude's settings, so it must not change.
const SHARED_DATA_DIR_NAME: &str = "codedesk";
/// Its name before 1.0: a Claude connection made there moves (decision #262).
const OLD_SHARED_DATA_DIR_NAME: &str = "aterminal";

/// Background threads that must stop before the terminals are ended.
struct Monitors {
    foreground: ForegroundMonitor,
    agents: Ticker,
    usage: Ticker,
    sessions: Ticker,
    /// Hand edits of `settings.json`. `None` if the watch couldn't start (then
    /// edits apply at the next start).
    settings: Option<core_fs::LocalWatch>,
}

// The test server lets any local program drive the app.
#[cfg(all(feature = "e2e", not(debug_assertions)))]
compile_error!("the `e2e` feature is only for debug builds (decision #230)");

/// Builds and runs the desktop app. Blocks until the app exits.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launched = Instant::now();
    let context = tauri::generate_context!();
    // Before Tauri reads anything from the app's folders (decision #251).
    let moved = match old_name::base_folders() {
        Ok(bases) => {
            old_name::move_folders(&bases, old_name::OLD_APP_ID, &context.config().identifier)
        }
        Err(error) => vec![old_name::Moved::Failed {
            from: "~".into(),
            error: error.to_string(),
        }],
    };
    let builder = tauri::Builder::default();
    // Listens only when the test runner sets `TAURI_WEBDRIVER_PORT`.
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    let app = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(window_state::plugin())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::update::PendingUpdate::default())
        .setup(move |app| {
            // Tauri panics when this closure returns an error.
            if let Err(error) = start(app, launched, &moved) {
                show_start_error(app.handle(), error.as_ref());
            }
            Ok(())
        })
        // `pnpm perf` waits for this line to time the start.
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                tracing::info!(ms = launched.elapsed().as_millis(), "page loaded");
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::agents::agent_signals,
            commands::agents::agents_installed,
            commands::agents::agent_continue_command,
            commands::agents::agent_changed_by,
            commands::agents::agent_notify,
            commands::app::app_version,
            commands::app::app_home_dir,
            commands::config::config_get,
            commands::config::config_set,
            commands::folders::folders_recent,
            commands::folders::folders_open,
            commands::folders::folders_last,
            commands::folders::folders_set_last,
            commands::folders::folders_recent_servers,
            commands::folders::folders_open_server,
            commands::fs::fs_watch,
            commands::fs::fs_watch_dirs,
            commands::fs::fs_unwatch,
            commands::fs::fs_list_dir,
            commands::fs::fs_reveal,
            commands::fs::fs_read_file,
            commands::fs::fs_read_image,
            commands::fs::fs_open_external,
            commands::fs::fs_find_files,
            commands::git::git_status,
            commands::pty::pty_spawn,
            commands::pty::pty_write,
            commands::pty::pty_resize,
            commands::pty::pty_ack,
            commands::pty::pty_kill,
            commands::pty::pty_detach,
            commands::pty::pty_foreground,
            commands::settings::settings_get,
            commands::settings::settings_set,
            commands::settings::settings_choices,
            commands::settings::settings_open_file,
            commands::ssh::ssh_hosts_list,
            commands::ssh::ssh_hosts_config,
            commands::ssh::ssh_hosts_save,
            commands::ssh::ssh_hosts_remove,
            commands::ssh::ssh_connect,
            commands::ssh::ssh_disconnect,
            commands::ssh::ssh_retry_now,
            commands::update::update_check,
            commands::update::update_install,
            commands::ssh::ssh_round_trip,
            commands::ssh_files::ssh_home,
            commands::ssh_files::ssh_folders,
            commands::ssh::ssh_sessions,
            commands::ssh::ssh_session_stop,
            commands::ssh::ssh_install_helper,
            commands::ssh::ssh_helper_hosts,
            commands::ssh::ssh_remove_helper,
            commands::ssh::ssh_answer,
            commands::usage::usage_get,
            commands::usage::usage_connect_claude,
            commands::usage::usage_disconnect_claude,
            commands::usage::usage_sessions,
            commands::usage::usage_context,
        ])
        .build(context);

    let app = match app {
        Ok(app) => app,
        Err(error) => {
            // Logging may not be ready yet, so write straight to stderr.
            eprintln!("CodeDesk failed to start: {error}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(monitors) = app.try_state::<Mutex<Monitors>>() {
                let mut monitors = monitors.lock().unwrap_or_else(PoisonError::into_inner);
                monitors.foreground.stop();
                monitors.agents.stop();
                monitors.usage.stop();
                monitors.sessions.stop();
                // Saves while quitting must not reload the settings.
                drop(monitors.settings.take());
            }
            // No terminal program of this computer may outlive the app (no orphans, no
            // zombies). Busy ones on servers stay, if aterm-helper has them.
            if let Some(state) = app.try_state::<AppState>() {
                state.pty.shutdown(PTY_SHUTDOWN_TIMEOUT);
                tauri::async_runtime::block_on(state.connections.shutdown());
                // The window saves its layout while it closes.
                if !state.saves.wait(STATE_SAVE_TIMEOUT) {
                    tracing::warn!("quit before everything was saved");
                }
            }
            tracing::info!("app stopped");
        }
    });
}

/// Everything the app needs before the window can be used.
fn start(
    app: &mut App,
    launched: Instant,
    moved: &[old_name::Moved],
) -> Result<(), Box<dyn std::error::Error>> {
    let log_dir = app.path().app_log_dir()?;
    let log_guard = logging::init(&log_dir)?;
    app.manage(log_guard);
    old_name::log(moved);
    let config_dir = app.path().app_config_dir()?;
    // Hosts, folders and window state: only the user may read them (12.18).
    if let Err(error) = core_common::make_private_dir(&config_dir) {
        tracing::warn!(%error, "couldn't make the config folder private");
    }
    let config = Arc::new(core_config::StateStore::open(&config_dir)?);
    let settings = Arc::new(core_config::SettingsStore::open(&config_dir, &config)?);
    let events = Arc::new(events::TauriWatchEvents {
        app: app.handle().clone(),
    });
    let handle = app.handle().clone();
    let agents = Arc::new(AgentService::new(Box::new(move |event| {
        events::emit_agent_event(&handle, event);
    })));
    let (usage, sessions) = usage_services(app.handle())?;
    let state = AppState::new(
        config,
        Arc::clone(&settings),
        ssh::start(app.handle())?,
        events,
        agents,
        Arc::new(usage),
        Arc::new(sessions),
    );
    settings_apply::apply(&state, &state.settings.settings());
    let monitors = Monitors {
        foreground: start_foreground_monitor(app.handle().clone(), &state)?,
        agents: start_agent_ticker(&state)?,
        usage: start_usage_ticker(&state)?,
        sessions: start_session_ticker(&state)?,
        settings: settings_watch::start(app.handle().clone(), settings)
            .inspect_err(|error| tracing::warn!(%error, "can't watch the settings file"))
            .ok(),
    };
    app.manage(state);
    app.manage(Mutex::new(monitors));
    notifications::listen_for_clicks(app.handle())?;
    let ms = launched.elapsed().as_millis();
    tracing::info!(version = %app.package_info().version, ms, "app started");
    Ok(())
}

/// The app can't run: says why and quits. Without `AppState` every command of the
/// window fails, so it is hidden.
fn show_start_error(app: &AppHandle, error: &dyn std::error::Error) {
    tracing::error!(%error, "the app couldn't start");
    eprintln!("CodeDesk failed to start: {error}");
    for window in app.webview_windows().values() {
        if let Err(error) = window.hide() {
            tracing::debug!(%error, "couldn't hide the window");
        }
    }
    let handle = app.clone();
    app.dialog()
        .message(format!("CodeDesk can't start.\n\n{error}"))
        .title("CodeDesk")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

/// Look for agents that went quiet.
fn start_agent_ticker(state: &AppState) -> Result<Ticker, AppError> {
    let agents = Arc::clone(&state.agents);
    Ticker::start("agent-ticker", AGENT_TICK_INTERVAL, move || {
        agents.tick(Moment::now());
    })
    .map_err(|error| AppError::internal(error.to_string()))
}

/// Where claude and codex keep their files, and where our status line helper lives.
fn usage_services(app: &AppHandle) -> Result<(UsageService, SessionInfoService), tauri::Error> {
    let home = app.path().home_dir()?;
    let shared = app.path().data_dir()?.join(SHARED_DATA_DIR_NAME);
    let claude_dir = agent_dir(&home, "CLAUDE_CONFIG_DIR", ".claude");
    let claude = ClaudeBridge::new(&claude_dir, &shared, &app.path().app_config_dir()?);
    match claude.move_from_old(&app.path().data_dir()?.join(OLD_SHARED_DATA_DIR_NAME)) {
        Ok(true) => tracing::info!("Claude status line helper moved to the new folder"),
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "couldn't move the Claude status line helper"),
    }
    let codex = agent_dir(&home, "CODEX_HOME", ".codex");
    let (limits_app, sessions_app) = (app.clone(), app.clone());
    let sessions = SessionInfoService::new(
        claude.sessions_dir(),
        &codex,
        Box::new(move |sessions| events::emit_sessions(&sessions_app, sessions)),
    );
    let usage = UsageService::new(
        claude,
        CodexUsage::new(&codex),
        Box::new(move |usage| events::emit_usage(&limits_app, usage)),
    );
    Ok((usage, sessions))
}

/// An agent's own folder: from its environment variable, else in the home folder.
fn agent_dir(home: &Path, variable: &str, name: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(name))
}

/// Look for new limits of claude and codex.
fn start_usage_ticker(state: &AppState) -> Result<Ticker, AppError> {
    let usage = Arc::clone(&state.usage);
    let mut first = true;
    Ticker::start("usage-ticker", USAGE_POLL_INTERVAL, move || {
        if std::mem::take(&mut first) {
            usage.refresh_bridge();
        }
        usage.poll();
    })
    .map_err(|error| AppError::internal(error.to_string()))
}

/// Look for new model, effort and context of the agents in the terminals.
fn start_session_ticker(state: &AppState) -> Result<Ticker, AppError> {
    let sessions = Arc::clone(&state.sessions);
    let pty = state.pty.clone();
    Ticker::start("session-ticker", SESSION_INFO_POLL_INTERVAL, move || {
        let running = pty.foreground_all();
        let open: Vec<SessionId> = running.iter().map(|(id, _)| *id).collect();
        let terminals: Vec<Terminal> = running
            .into_iter()
            .filter_map(|(session_id, process)| {
                let process = process?;
                Some(Terminal {
                    session_id,
                    agent: registry::by_program(&process.name).map(|agent| agent.id),
                    // Not for programs on servers: their files are not here.
                    pid: process.pid?,
                    is_shell: process.is_shell,
                })
            })
            .collect();
        sessions.poll(&open, &terminals);
    })
    .map_err(|error| AppError::internal(error.to_string()))
}

/// Send `pty://foreground` whenever a terminal's foreground program changes, and
/// tell the agent detection.
fn start_foreground_monitor(
    app: AppHandle,
    state: &AppState,
) -> Result<ForegroundMonitor, AppError> {
    let agents = Arc::clone(&state.agents);
    let monitor = ForegroundMonitor::start(
        state.pty.clone(),
        PTY_FOREGROUND_POLL_INTERVAL,
        Box::new(move |session_id, process| {
            let program = process.as_ref().map(|p| (p.name.as_str(), p.is_shell));
            agents.foreground(session_id, program, Moment::now());
            let payload = PtyForegroundPayload {
                session_id,
                process,
            };
            if let Err(error) = app.emit(PTY_FOREGROUND_EVENT, payload) {
                tracing::debug!(%error, "couldn't send the foreground event");
            }
        }),
    )?;
    Ok(monitor)
}
