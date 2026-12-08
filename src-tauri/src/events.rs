//! Names and payloads of events sent from Rust to the frontend (tech-spec §4).
//! Frontend twins live in `src/lib/ipc/` (e.g. `PTY_EXIT_EVENT` in `pty.ts`).

use core_agents::{AgentEvent, AgentStatus};
use core_common::{SessionId, WatchId};
use core_config::SettingsSnapshot;
use core_git::GitStatus;
use core_pty::{ExitInfo, ForegroundProcess};
use core_ssh::{ConnectionInfo, Question};
use core_usage::{AgentUsage, SessionInfo};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::watches::{Routed, WatchEvents};

/// A terminal session's program has ended (after its last output).
pub const PTY_EXIT_EVENT: &str = "pty://exit";

/// Payload of [`PTY_EXIT_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyExitPayload {
    /// The session that ended.
    pub session_id: SessionId,
    /// How it ended.
    #[serde(flatten)]
    pub exit: ExitInfo,
}

/// The program in a session's foreground changed (`bash` → `claude`).
pub const PTY_FOREGROUND_EVENT: &str = "pty://foreground";

/// Payload of [`PTY_FOREGROUND_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyForegroundPayload {
    /// The session whose program changed.
    pub session_id: SessionId,
    /// The program now in front; `null` if it can't be found.
    pub process: Option<ForegroundProcess>,
}

/// What the agent in a terminal does changed.
pub const AGENT_STATE_EVENT: &str = "agent://state";

/// Payload of [`AGENT_STATE_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatePayload {
    /// The terminal.
    pub session_id: SessionId,
    /// Its agent and state.
    #[serde(flatten)]
    pub status: AgentStatus,
}

/// The user typed the name of an agent that isn't installed.
pub const AGENT_NOT_FOUND_EVENT: &str = "agent://not-found";

/// Payload of [`AGENT_NOT_FOUND_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentNotFoundPayload {
    /// The terminal.
    pub session_id: SessionId,
    /// Agent id.
    pub agent: &'static str,
}

/// A system notification was clicked: show this terminal's tab.
pub const AGENT_OPEN_EVENT: &str = "agent://open";

/// Payload of [`AGENT_OPEN_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOpenPayload {
    /// The terminal.
    pub session_id: SessionId,
}

/// Sends an agent event to the window.
pub fn emit_agent_event(app: &AppHandle, event: AgentEvent) {
    let sent = match event {
        AgentEvent::Status(session_id, status) => {
            app.emit(AGENT_STATE_EVENT, AgentStatePayload { session_id, status })
        }
        AgentEvent::NotFound(session_id, agent) => app.emit(
            AGENT_NOT_FOUND_EVENT,
            AgentNotFoundPayload { session_id, agent },
        ),
    };
    if let Err(error) = sent {
        tracing::debug!(%error, "couldn't send an agent event");
    }
}

/// Claude or Codex limits changed. Payload: all agents, as from `usage_get`.
pub const USAGE_UPDATED_EVENT: &str = "usage://updated";

/// Sends the limits to the window.
pub fn emit_usage(app: &AppHandle, usage: &[AgentUsage]) {
    if let Err(error) = app.emit(USAGE_UPDATED_EVENT, usage) {
        tracing::debug!(%error, "couldn't send usage://updated");
    }
}

/// Model, effort or context of an agent in a terminal changed. Payload: all
/// terminals with an agent, as from `usage_sessions`.
pub const USAGE_SESSIONS_EVENT: &str = "usage://sessions";

/// Sends the infos to the window.
pub fn emit_sessions(app: &AppHandle, sessions: &[SessionInfo]) {
    if let Err(error) = app.emit(USAGE_SESSIONS_EVENT, sessions) {
        tracing::debug!(%error, "couldn't send usage://sessions");
    }
}

/// The settings changed (in the app or in the file). Payload: [`SettingsSnapshot`],
/// as from `settings_get`.
pub const SETTINGS_CHANGED_EVENT: &str = "settings://changed";

/// Sends the settings to the window.
pub fn emit_settings(app: &AppHandle, snapshot: &SettingsSnapshot) {
    if let Err(error) = app.emit(SETTINGS_CHANGED_EVENT, snapshot) {
        tracing::warn!(%error, "couldn't send settings://changed");
    }
}

/// A connection to a server changed its state. Payload: [`ConnectionInfo`].
pub const SSH_STATE_EVENT: &str = "ssh://state";

/// Sends the state of a connection to the window.
pub fn emit_connection(app: &AppHandle, info: &ConnectionInfo) {
    if let Err(error) = app.emit(SSH_STATE_EVENT, info) {
        tracing::warn!(%error, "couldn't send ssh://state");
    }
}

/// The app must ask the user something while connecting.
pub const SSH_QUESTION_EVENT: &str = "ssh://question";

/// Payload of [`SSH_QUESTION_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshQuestionPayload {
    /// For `ssh_answer`.
    pub question_id: u64,
    /// Name of the saved host.
    pub host_name: String,
    /// `user@host` for password questions.
    pub address: String,
    /// What to ask.
    pub question: Question,
}

/// A question needs no answer any more (connecting was cancelled). Payload: its id.
pub const SSH_QUESTION_CLOSED_EVENT: &str = "ssh://question-closed";

/// Folders in a watched root changed (entries created, deleted, renamed; files written).
pub const FS_CHANGED_EVENT: &str = "fs://changed";

/// Payload of [`FS_CHANGED_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FsChangedPayload {
    /// The watch (one per open folder).
    pub watch_id: WatchId,
    /// Changed folders relative to the root, `/`-separated (`""` = the root).
    pub dirs: Vec<String>,
    /// Folders with a file whose content was written (same format).
    pub content_dirs: Vec<String>,
    /// Events were lost: re-list every shown folder.
    pub rescan: bool,
    /// Watching some folder failed: it won't update by itself.
    pub watch_error: Option<String>,
}

/// A fresh git status for a watched root.
pub const GIT_STATUS_EVENT: &str = "git://status";

/// Payload of [`GIT_STATUS_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusPayload {
    /// The watch (one per open folder).
    pub watch_id: WatchId,
    /// Marks, ignored paths and branch.
    pub status: GitStatus,
}

/// Sends watch events to the window.
pub struct TauriWatchEvents {
    /// The running app.
    pub app: AppHandle,
}

impl WatchEvents for TauriWatchEvents {
    fn fs_changed(&self, watch_id: WatchId, change: Routed) {
        let payload = FsChangedPayload {
            watch_id,
            dirs: change.dirs,
            content_dirs: change.content_dirs,
            rescan: change.rescan,
            watch_error: change.watch_error,
        };
        if let Err(error) = self.app.emit(FS_CHANGED_EVENT, payload) {
            tracing::debug!(%error, "couldn't send fs://changed");
        }
    }

    fn git_status(&self, watch_id: WatchId, status: GitStatus) {
        if let Err(error) = self
            .app
            .emit(GIT_STATUS_EVENT, GitStatusPayload { watch_id, status })
        {
            tracing::debug!(%error, "couldn't send git://status");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_payload_is_flat_camel_case() {
        let session_id = SessionId::new();
        let payload = PtyExitPayload {
            session_id,
            exit: ExitInfo {
                code: 2,
                signal: Some("Hangup".into()),
                lost: false,
                moved: false,
            },
        };
        assert_eq!(
            serde_json::to_value(payload).unwrap(),
            serde_json::json!({
                "sessionId": session_id.to_string(),
                "code": 2,
                "signal": "Hangup",
                "lost": false,
                "moved": false,
            })
        );
    }

    #[test]
    fn fs_changed_payload_is_camel_case() {
        let watch_id = WatchId::new();
        let payload = FsChangedPayload {
            watch_id,
            dirs: vec![String::new(), "src".into()],
            content_dirs: vec!["lib".into()],
            rescan: false,
            watch_error: None,
        };
        assert_eq!(
            serde_json::to_value(payload).unwrap(),
            serde_json::json!({
                "watchId": watch_id.to_string(),
                "dirs": ["", "src"],
                "contentDirs": ["lib"],
                "rescan": false,
                "watchError": null,
            })
        );
    }

    #[test]
    fn git_status_payload_is_camel_case() {
        let watch_id = WatchId::new();
        let payload = GitStatusPayload {
            watch_id,
            status: GitStatus::not_a_repo(),
        };
        let json = serde_json::to_value(payload).unwrap();
        assert_eq!(json["watchId"], watch_id.to_string());
        assert_eq!(json["status"]["repo"], false);
    }

    #[test]
    fn agent_state_payload_is_flat_camel_case() {
        let session_id = SessionId::new();
        let payload = AgentStatePayload {
            session_id,
            status: AgentStatus {
                agent: Some("claude"),
                state: core_agents::AgentState::Needs,
                kind: Some(core_agents::NeedKind::Permission),
                message: Some("Run tests?".into()),
            },
        };
        assert_eq!(
            serde_json::to_value(payload).unwrap(),
            serde_json::json!({
                "sessionId": session_id.to_string(),
                "agent": "claude",
                "state": "needs",
                "kind": "permission",
                "message": "Run tests?",
            })
        );
    }

    #[test]
    fn usage_payload_is_camel_case() {
        let usage = AgentUsage {
            agent: "claude",
            connected: true,
            session_info: false,
            windows: vec![core_usage::UsageWindow {
                minutes: 300,
                used_percent: 72.0,
                resets_at_ms: Some(5),
            }],
            updated_at_ms: None,
        };
        assert_eq!(
            serde_json::to_value([usage]).unwrap(),
            serde_json::json!([{
                "agent": "claude",
                "connected": true,
                "sessionInfo": false,
                "windows": [{ "minutes": 300, "usedPercent": 72.0, "resetsAtMs": 5 }],
                "updatedAtMs": null,
            }])
        );
    }

    #[test]
    fn sessions_payload_is_flat_camel_case() {
        let session_id = SessionId::new();
        let info = SessionInfo {
            session_id,
            agent: "codex",
            found: true,
            details: core_usage::SessionDetails {
                model: Some("gpt-6.2-sol".into()),
                effort: None,
                used_percent: Some(8.5),
                used_tokens: Some(51_000),
                window_tokens: Some(475_000),
            },
        };
        assert_eq!(
            serde_json::to_value([info]).unwrap(),
            serde_json::json!([{
                "sessionId": session_id.to_string(),
                "agent": "codex",
                "found": true,
                "model": "gpt-6.2-sol",
                "effort": null,
                "usedPercent": 8.5,
                "usedTokens": 51000,
                "windowTokens": 475_000,
            }])
        );
    }

    #[test]
    fn foreground_payload_is_camel_case() {
        let session_id = SessionId::new();
        let payload = PtyForegroundPayload {
            session_id,
            process: Some(ForegroundProcess {
                pid: Some(7),
                name: "claude".into(),
                is_shell: false,
            }),
        };
        assert_eq!(
            serde_json::to_value(payload).unwrap(),
            serde_json::json!({
                "sessionId": session_id.to_string(),
                "process": { "pid": 7, "name": "claude", "isShell": false },
            })
        );
    }
}
