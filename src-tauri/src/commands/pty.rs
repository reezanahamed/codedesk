//! `pty_*` commands: terminal sessions. Frontend: `src/lib/ipc/pty.ts`.
//!
//! Output streams through one Tauri `Channel` per session as raw bytes
//! (`InvokeResponseBody::Raw` arrives in JS as an `ArrayBuffer`; a
//! `Channel<Vec<u8>>` would be a slow JSON number array). Commands are `async`
//! so they never run on (and block) the main thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use core_agents::setup::{SCRIPT_VAR, remote_shell, shell_args, user_shell};
use core_agents::{Moment, SetupAction, setup_script};
use core_common::{Location, SessionId};
use core_pty::{
    ForegroundProcess, OutputSink, PtySize, SessionExitSink, SpawnOptions, binary_string_to_bytes,
};
use core_ssh::{ConnectionManager, HelperPty, RemotePty, ReplaySink, Wanted};
use serde::Deserialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, State};

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::events::{PTY_EXIT_EVENT, PtyExitPayload};
use crate::state::AppState;

/// What the frontend asks to start.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnRequest {
    /// This computer or a server.
    pub location: Location,
    /// Start folder (absolute). `None` = home folder.
    pub cwd: Option<String>,
    /// First size, from the renderer's fit.
    pub cols: u16,
    /// First size, from the renderer's fit.
    pub rows: u16,
    /// Install or update an agent instead of only starting the shell.
    #[serde(default)]
    pub setup: Option<PtySetup>,
    /// On a server: with aterm-helper, so that it outlives the connection.
    #[serde(default)]
    pub keep_running: bool,
    /// On a server: show this running terminal instead of starting one.
    #[serde(default)]
    pub attach: Option<SessionId>,
}

/// An `install · <agent>` tab. Only names a known agent: the command itself
/// always comes from the registry in `core-agents`.
#[derive(Debug, Deserialize)]
pub struct PtySetup {
    /// Agent id.
    pub agent: String,
    /// Install or update.
    pub action: SetupAction,
}

impl PtySpawnRequest {
    /// What to start. `default_shell`: Settings → Shell (local tabs only;
    /// empty = the login shell).
    fn options(&self, default_shell: &str) -> Result<SpawnOptions, AppError> {
        let size = PtySize::new(self.cols, self.rows)?;
        let mut options = SpawnOptions::shell_in(self.cwd.as_ref().map(PathBuf::from), size);
        if let Some(setup) = &self.setup {
            let script = setup_script(&setup.agent, setup.action)?;
            let (shell, args) = if self.location.is_local() {
                (user_shell(), shell_args())
            } else {
                remote_shell()
            };
            options.shell = Some(shell);
            options.args = args;
            options.env.push((SCRIPT_VAR.to_owned(), script));
        } else if self.location.is_local()
            && !default_shell.is_empty()
            && !options.use_shell(default_shell)
        {
            // Uninstalled since it was picked: the login shell still works.
            tracing::warn!("the default shell from the settings is missing; using the login shell");
        }
        Ok(options)
    }
}

/// What starts the terminal.
enum Backend {
    Local,
    Remote(RemotePty),
    Helper(SessionId, HelperPty),
}

impl PtySpawnRequest {
    /// The start folder if it is on this computer: "changed by" marks compare it
    /// with local files only.
    fn local_folder(&self) -> Option<PathBuf> {
        let local = matches!(self.location, Location::Local);
        self.cwd.as_ref().filter(|_| local).map(PathBuf::from)
    }

    /// `replaying` is true while old output is shown again.
    fn backend(
        &self,
        connections: &ConnectionManager,
        replaying: &Arc<AtomicBool>,
        channel: &Channel<InvokeResponseBody>,
    ) -> Result<Backend, AppError> {
        let Location::Remote { connection_id } = self.location else {
            return Ok(Backend::Local);
        };
        let runtime = tauri::async_runtime::handle().inner().clone();
        if !self.keep_running && self.attach.is_none() {
            return Ok(Backend::Remote(connections.pty(connection_id, runtime)?));
        }
        let (session, wanted) = match self.attach {
            Some(session) => (session, Wanted::Running),
            None => (SessionId::new(), Wanted::New),
        };
        let (replaying, channel) = (Arc::clone(replaying), channel.clone());
        let on_replay: ReplaySink = Arc::new(move |replays| {
            replaying.store(replays, Ordering::Relaxed);
            let message = format!(r#"{{"replay":{replays}}}"#);
            if let Err(error) = channel.send(InvokeResponseBody::Json(message)) {
                tracing::debug!(%error, "a replay couldn't be announced (window gone?)");
            }
        });
        let pty = connections.helper_pty(connection_id, runtime, session, wanted, on_replay)?;
        Ok(Backend::Helper(session, pty))
    }
}

/// Start the user's shell. Output goes to `on_output`; the end is announced
/// with the `pty://exit` event.
#[tauri::command]
pub async fn pty_spawn(
    app: AppHandle,
    state: State<'_, AppState>,
    request: PtySpawnRequest,
    on_output: Channel<InvokeResponseBody>,
) -> Result<SessionId, AppError> {
    let options = request.options(&state.settings.settings().shell.default_shell)?;
    // The output callback is made before the session has an id.
    let session: Arc<OnceLock<SessionId>> = Arc::default();
    let output_session = Arc::clone(&session);
    let (output_agents, exit_agents) = (Arc::clone(&state.agents), Arc::clone(&state.agents));
    let replaying: Arc<AtomicBool> = Arc::default();
    let backend = request.backend(&state.connections, &replaying, &on_output)?;
    let on_output: OutputSink = Box::new(move |bytes| {
        // Old output says nothing about what an agent does now.
        if let Some(id) = output_session.get()
            && !replaying.load(Ordering::Relaxed)
        {
            output_agents.output(*id, &bytes, Moment::now());
        }
        if let Err(error) = on_output.send(InvokeResponseBody::Raw(bytes)) {
            tracing::debug!(%error, "terminal output dropped (window gone?)");
        }
    });
    let on_exit: SessionExitSink = Box::new(move |session_id, exit| {
        exit_agents.session_ended(session_id, Moment::now());
        let payload = PtyExitPayload { session_id, exit };
        if let Err(error) = app.emit(PTY_EXIT_EVENT, payload) {
            tracing::warn!(%error, "couldn't send the terminal exit event");
        }
    });
    let pty = state.pty.clone();
    // Servers take their time to answer.
    let id = run_blocking(move || {
        Ok(match backend {
            Backend::Local => pty.spawn(options, on_output, on_exit)?,
            Backend::Remote(remote) => pty.spawn_with(&remote, options, on_output, on_exit)?,
            Backend::Helper(id, helper) => {
                pty.spawn_as(id, &helper, options, on_output, on_exit)?;
                id
            }
        })
    })
    .await?;
    let root = request.local_folder();
    state
        .agents
        .session_started(id, root, request.setup.is_some());
    let _ = session.set(id);
    // The monitor may have looked before the line above; ask again. An error
    // means the program has already ended.
    match state.pty.foreground(id) {
        Ok(process) => {
            let program = process.as_ref().map(|p| (p.name.as_str(), p.is_shell));
            state.agents.foreground(id, program, Moment::now());
        }
        Err(_) => state.agents.session_ended(id, Moment::now()),
    }
    Ok(id)
}

/// Keyboard input. Normal text is sent as UTF-8; with `binary` each char of
/// `data` is one raw byte (xterm.js "binary string", e.g. old mouse reports).
#[tauri::command]
pub async fn pty_write(
    state: State<'_, AppState>,
    session_id: SessionId,
    data: String,
    binary: bool,
) -> Result<(), AppError> {
    let bytes = if binary {
        binary_string_to_bytes(&data)
    } else {
        data.into_bytes()
    };
    state.agents.input(session_id, &bytes, Moment::now());
    Ok(state.pty.write(session_id, bytes)?)
}

/// New terminal size after the panel or window changed.
#[tauri::command]
pub async fn pty_resize(
    state: State<'_, AppState>,
    session_id: SessionId,
    cols: u16,
    rows: u16,
) -> Result<(), AppError> {
    Ok(state.pty.resize(session_id, PtySize::new(cols, rows)?)?)
}

/// The renderer has drawn `bytes` of output (flow control).
#[tauri::command]
pub async fn pty_ack(
    state: State<'_, AppState>,
    session_id: SessionId,
    bytes: usize,
) -> Result<(), AppError> {
    Ok(state.pty.ack(session_id, bytes)?)
}

/// End the session's program (hang up, then force after a grace period).
#[tauri::command]
pub async fn pty_kill(state: State<'_, AppState>, session_id: SessionId) -> Result<(), AppError> {
    Ok(state.pty.kill(session_id)?)
}

/// Stop showing a session. With aterm-helper its program runs on, else it ends.
#[tauri::command]
pub async fn pty_detach(state: State<'_, AppState>, session_id: SessionId) -> Result<(), AppError> {
    Ok(state.pty.detach(session_id)?)
}

/// The program in the session's foreground right now (`null` if unknown).
/// Used before closing a tab; labels follow `pty://foreground` events.
#[tauri::command]
pub async fn pty_foreground(
    state: State<'_, AppState>,
    session_id: SessionId,
) -> Result<Option<ForegroundProcess>, AppError> {
    Ok(state.pty.foreground(session_id)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(extra: &str) -> PtySpawnRequest {
        let json =
            format!(r#"{{"location":{{"kind":"local"}},"cwd":null,"cols":80,"rows":24{extra}}}"#);
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn setup_runs_only_the_registry_command() {
        assert_eq!(request("").options("").unwrap().shell, None);
        let setup = request(r#","setup":{"agent":"codex","action":"install"}"#);
        let options = setup.options("/bin/sh").unwrap();
        assert_eq!(options.args, shell_args());
        assert_eq!(options.env[0].0, SCRIPT_VAR);
        assert!(options.env[0].1.contains("codex/install.sh"));

        let mut remote = request(r#","setup":{"agent":"codex","action":"install"}"#);
        let connection_id = core_common::ConnectionId::new();
        remote.location = Location::Remote { connection_id };
        let options = remote.options("/bin/sh").unwrap();
        // Not the path of this computer's shell.
        assert_eq!(options.shell.as_deref(), Some("sh"));
        assert_eq!(options.args, remote_shell().1);

        let unknown = request(r#","setup":{"agent":"rm -rf ~","action":"install"}"#);
        assert_eq!(unknown.options("").unwrap_err().code, "agent_unknown");
    }

    #[test]
    fn the_default_shell_is_only_for_local_tabs() {
        let local = request("").options("/bin/sh").unwrap();
        assert_eq!(local.shell.as_deref(), Some("/bin/sh"));
        assert_eq!(local.args, ["-l"]);
        assert_eq!(request("").options("/no/such/shell").unwrap().shell, None);

        let mut remote = request("");
        let connection_id = core_common::ConnectionId::new();
        remote.location = Location::Remote { connection_id };
        assert_eq!(remote.options("/bin/sh").unwrap().shell, None);
    }

    #[test]
    fn only_local_tabs_have_a_folder_for_changed_by() {
        let mut tab = request("");
        tab.cwd = Some("/home/u/shop".into());
        assert_eq!(tab.local_folder(), Some(PathBuf::from("/home/u/shop")));
        let connection_id = core_common::ConnectionId::new();
        tab.location = Location::Remote { connection_id };
        assert_eq!(tab.local_folder(), None);
    }
}
