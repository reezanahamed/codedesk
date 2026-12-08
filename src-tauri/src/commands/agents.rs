//! `agent_*` commands: agent states, installed agents, attribution and
//! notifications. Frontend: `src/lib/ipc/agents.ts`.

use std::sync::Arc;

use core_agents::status::{Report, ReportedState, parse_report};
use core_agents::{AgentInfo, AgentSignal, Moment, check_installed, registry};
use core_common::limits::{AGENT_SIGNALS_MAX, NOTIFICATION_MAX_CHARS};
use core_common::text::clean_line_to;
use core_common::{Location, SessionId};
use core_pty::env::names_to_remove;
use core_usage::CodexReport;
use core_usage::codex::CODEX;
use tauri::{AppHandle, State};

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::notifications;
use crate::state::AppState;

/// Escape sequences the renderer saw in a session's output, oldest first.
#[tauri::command]
pub async fn agent_signals(
    state: State<'_, AppState>,
    session_id: SessionId,
    signals: Vec<AgentSignal>,
) -> Result<(), AppError> {
    let now = Moment::now();
    state.agents.signals(session_id, &signals, now);
    // Only codex's own titles say something about its session: many shells set one
    // with every prompt, and vim, htop or ssh set theirs while codex is suspended.
    let codex_in_front = || {
        let process = state.pty.foreground(session_id).ok().flatten();
        process.is_some_and(|process| is_codex(&process.name))
    };
    // Model and context come from files on this computer: not for servers, whose
    // terminals have no process here.
    if state.pty.pid(session_id).ok().flatten().is_none() {
        return Ok(());
    }
    for signal in signals.iter().take(AGENT_SIGNALS_MAX) {
        match signal {
            AgentSignal::Title { text } => {
                if codex_in_front() {
                    state.sessions.title(session_id, text);
                }
            }
            AgentSignal::Status { payload } => {
                if let Some(report) = codex_report(payload) {
                    state.sessions.codex_report(session_id, report, now.unix_ms);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The foreground program `name` is codex.
fn is_codex(name: &str) -> bool {
    registry::by_program(name).is_some_and(|agent| agent.id == CODEX)
}

/// The state in an OSC 7501 report, if codex sent it.
fn codex_report(payload: &str) -> Option<CodexReport> {
    let Report::Set { record, .. } = parse_report(payload)? else {
        return None;
    };
    if registry::by_app(&record.app?)?.id != CODEX {
        return None;
    }
    match record.state {
        ReportedState::Idle => Some(CodexReport::Idle),
        ReportedState::Working => Some(CodexReport::Working),
        ReportedState::Blocked => Some(CodexReport::Blocked),
        // Both end a turn.
        ReportedState::Done | ReportedState::Error => Some(CodexReport::Done),
    }
}

/// The agents the app can install: installed or not, version, what is missing.
/// Takes a moment (starts the user's shell).
#[tauri::command]
pub async fn agents_installed() -> Result<Vec<AgentInfo>, AppError> {
    run_blocking(|| {
        let names = names_to_remove(std::env::vars_os().map(|(name, _)| name));
        Ok(check_installed(&names)?)
    })
    .await
}

/// What continues the agent's last conversation (`claude --continue`); null =
/// none known.
#[tauri::command]
pub async fn agent_continue_command(agent: String) -> Result<Option<String>, AppError> {
    Ok(registry::continue_command(&agent).map(str::to_owned))
}

/// Agents that were working above `path` (inside the open folder `root`) when it
/// was last changed. Empty = not changed by an agent the app saw.
#[tauri::command]
pub async fn agent_changed_by(
    state: State<'_, AppState>,
    location: Location,
    root: String,
    path: String,
    modified_ms: u64,
) -> Result<Vec<&'static str>, AppError> {
    let watches = Arc::clone(&state.watches);
    let agents = Arc::clone(&state.agents);
    run_blocking(move || {
        let path = watches.resolve(location, &root, &path)?.path;
        // The agents' folders are paths on this computer: a server path that looks
        // the same is another file.
        if !location.is_local() {
            return Ok(Vec::new());
        }
        Ok(agents.changed_by(&path, modified_ms))
    })
    .await
}

/// Shows a system notification. A click on it sends `agent://open`.
#[tauri::command]
pub async fn agent_notify(
    app: AppHandle,
    session_id: SessionId,
    title: String,
    body: String,
) -> Result<(), AppError> {
    let line = |text: &str| clean_line_to(text, NOTIFICATION_MAX_CHARS).unwrap_or_default();
    notifications::show(&app, session_id, &line(&title), &line(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_codex_reports_count() {
        let working = Some(CodexReport::Working);
        assert_eq!(codex_report("state=working:app=codex"), working);
        assert_eq!(
            codex_report("state=idle:app=codex"),
            Some(CodexReport::Idle)
        );
        for other in ["state=working:app=claude-code", "state=working", "?", ""] {
            assert_eq!(codex_report(other), None, "{other}");
        }
    }

    /// Titles of vim, htop, ssh or the shell while codex is suspended don't count.
    #[test]
    fn only_titles_of_codex_count() {
        assert!(is_codex("codex"));
        for other in ["bash", "vim", "htop", "ssh", "claude"] {
            assert!(!is_codex(other), "{other}");
        }
    }
}
