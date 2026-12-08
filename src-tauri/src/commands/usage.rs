//! `usage_*` commands: Claude and Codex limits, and model, effort and context of
//! the agents in the terminals. Frontend: `src/lib/ipc/usage.ts`.

use std::sync::Arc;

use core_agents::registry;
use core_common::SessionId;
use core_usage::claude_bridge::CLAUDE;
use core_usage::{AgentUsage, ContextList, SessionInfo, UsageError, UsageService};
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// The limits of all agents, in panel order. Changes come as `usage://updated`.
#[tauri::command]
pub async fn usage_get(state: State<'_, AppState>) -> Result<Vec<AgentUsage>, AppError> {
    let usage = Arc::clone(&state.usage);
    run_blocking(move || Ok(usage.get())).await
}

/// Adds the helper to Claude's status line setting (the user said yes in screen 5).
#[tauri::command]
pub async fn usage_connect_claude(state: State<'_, AppState>) -> Result<Vec<AgentUsage>, AppError> {
    change(&state, UsageService::connect_claude).await
}

/// Puts Claude's status line setting back as it was.
#[tauri::command]
pub async fn usage_disconnect_claude(
    state: State<'_, AppState>,
) -> Result<Vec<AgentUsage>, AppError> {
    change(&state, UsageService::disconnect_claude).await
}

/// Model, effort and context of every terminal with claude or codex. Changes come
/// as `usage://sessions`.
#[tauri::command]
pub async fn usage_sessions(state: State<'_, AppState>) -> Result<Vec<SessionInfo>, AppError> {
    Ok(state.sessions.get())
}

/// The full context list of the claude in a terminal. Takes about 4 seconds
/// (starts a hidden claude), so only when the user asks for it.
#[tauri::command]
pub async fn usage_context(
    state: State<'_, AppState>,
    session_id: SessionId,
) -> Result<ContextList, AppError> {
    let process = state.pty.foreground(session_id)?.filter(|process| {
        registry::by_program(&process.name).is_some_and(|agent| agent.id == CLAUDE)
    });
    let Some(process) = process else {
        return Err(UsageError::Context("no claude runs in this terminal".into()).into());
    };
    let Some(pid) = process.pid else {
        return Err(UsageError::Context("claude runs on a server".into()).into());
    };
    let sessions = Arc::clone(&state.sessions);
    run_blocking(move || Ok(sessions.claude_context(session_id, pid)?)).await
}

async fn change(
    state: &AppState,
    action: fn(&UsageService) -> Result<(), UsageError>,
) -> Result<Vec<AgentUsage>, AppError> {
    let usage = Arc::clone(&state.usage);
    run_blocking(move || {
        action(&usage)?;
        Ok(usage.get())
    })
    .await
}
