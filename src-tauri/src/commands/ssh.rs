//! `ssh_*` commands: saved servers and connections. Frontend: `src/lib/ipc/ssh.ts`.

use std::sync::Arc;

use core_common::{ConnectionId, HostId, SessionId};
use core_config::{HelperHost, HelperHosts};
use core_ssh::{
    Answer, AuthMethod, HostStore, RunningSession, Secret, SshHost, default_auth,
    forget_unused_password, read_config,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::run_blocking;
use crate::error::AppError;
use crate::state::AppState;

/// `~/.ssh/config` for the hosts view and the Add host form.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConfigInfo {
    hosts: Vec<ConfigEntry>,
    /// First choice for "Log in with".
    default_auth: AuthMethod,
    /// User name on this computer.
    user: String,
}

/// A host of the file, ready to be saved.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigEntry {
    host: SshHost,
    /// Only reachable through another server: not possible yet.
    needs_proxy: bool,
}

/// The user's answer to a question. No `Debug`: it can hold a password.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SshAnswer {
    /// Cancel.
    No,
    /// Trust, or replace the key.
    Yes,
    /// A typed text.
    Secret {
        /// The text.
        text: String,
        /// Save it in the keychain.
        remember: bool,
    },
}

impl From<SshAnswer> for Answer {
    fn from(answer: SshAnswer) -> Self {
        match answer {
            SshAnswer::No => Self::No,
            SshAnswer::Yes => Self::Yes,
            SshAnswer::Secret { text, remember } => Self::Secret {
                secret: Secret::new(text),
                remember,
            },
        }
    }
}

fn local_user() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .unwrap_or_default()
}

/// The saved servers.
#[tauri::command]
pub async fn ssh_hosts_list(state: State<'_, AppState>) -> Result<Vec<SshHost>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(HostStore::new(&config).list()?)).await
}

/// The hosts in `~/.ssh/config` (never written).
#[tauri::command]
pub async fn ssh_hosts_config(state: State<'_, AppState>) -> Result<SshConfigInfo, AppError> {
    let dir = state.ssh_files.dir.clone();
    run_blocking(move || {
        let (user, default_auth) = (local_user(), default_auth(&dir));
        let hosts = read_config(&dir)?
            .iter()
            .map(|entry| ConfigEntry {
                host: entry.to_host(&user, &default_auth),
                needs_proxy: entry.needs_proxy,
            })
            .collect();
        Ok(SshConfigInfo {
            hosts,
            default_auth,
            user,
        })
    })
    .await
}

/// Adds or changes a server. `host.id` empty = new. Gives the saved server.
#[tauri::command]
pub async fn ssh_hosts_save(
    state: State<'_, AppState>,
    host: SshHostInput,
) -> Result<SshHost, AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    let secrets = Arc::clone(&state.ssh_files.secrets);
    run_blocking(move || {
        let _saving = saving;
        let store = HostStore::new(&config);
        let host = host.into_host();
        let old = store.get(host.id).ok();
        let saved = store.save(host)?;
        if let Some(old) = old {
            forget_unused_password(&old, &store.list()?, secrets.as_ref());
        }
        Ok(saved)
    })
    .await
}

/// A server from the form.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHostInput {
    id: Option<HostId>,
    name: String,
    host: String,
    port: u16,
    user: String,
    auth: AuthMethod,
}

impl SshHostInput {
    fn into_host(self) -> SshHost {
        SshHost {
            id: self.id.unwrap_or_default(),
            name: self.name,
            host: self.host,
            port: self.port,
            user: self.user,
            auth: self.auth,
        }
    }
}

/// Removes a server, its saved password and its connection.
#[tauri::command]
pub async fn ssh_hosts_remove(state: State<'_, AppState>, host_id: HostId) -> Result<(), AppError> {
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    let secrets = Arc::clone(&state.ssh_files.secrets);
    run_blocking(move || {
        let _saving = saving;
        let store = HostStore::new(&config);
        let old = store.get(host_id).ok();
        store.remove(host_id)?;
        HelperHosts::new(&config).forget(host_id)?;
        if let Some(old) = old {
            forget_unused_password(&old, &store.list()?, secrets.as_ref());
        }
        Ok(())
    })
    .await?;
    state.connections.disconnect_host(host_id);
    Ok(())
}

/// Connects to a saved server. Questions come as `ssh://question` events.
#[tauri::command]
pub async fn ssh_connect(
    state: State<'_, AppState>,
    host_id: HostId,
) -> Result<ConnectionId, AppError> {
    let config = Arc::clone(&state.config);
    let host = run_blocking(move || Ok(HostStore::new(&config).get(host_id)?)).await?;
    Ok(state.connections.connect(host).await?)
}

/// Ends a connection, or cancels connecting.
#[tauri::command]
pub async fn ssh_disconnect(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<(), AppError> {
    state.connections.disconnect(connection_id);
    Ok(())
}

/// "Reconnect now".
#[tauri::command]
pub async fn ssh_retry_now(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<(), AppError> {
    state.connections.retry_now(connection_id);
    Ok(())
}

/// Milliseconds to the server and back (status bar: "connected · 24 ms").
#[tauri::command]
pub async fn ssh_round_trip(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<u64, AppError> {
    let took = state.connections.round_trip(connection_id).await?;
    Ok(u64::try_from(took.as_millis()).unwrap_or(u64::MAX))
}

/// Programs that run on the server and aren't shown here.
#[tauri::command]
pub async fn ssh_sessions(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<Vec<RunningSession>, AppError> {
    Ok(state.connections.running_sessions(connection_id).await?)
}

/// Ends a program that isn't shown here.
#[tauri::command]
pub async fn ssh_session_stop(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
    session_id: SessionId,
) -> Result<(), AppError> {
    Ok(state.connections.stop_session(connection_id, session_id)?)
}

/// "Keep terminals running…": asks to install aterm-helper after all.
#[tauri::command]
pub async fn ssh_install_helper(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
) -> Result<(), AppError> {
    Ok(state.connections.install_helper(connection_id).await?)
}

/// Servers where the app has seen its helper (Settings → SSH).
#[tauri::command]
pub async fn ssh_helper_hosts(state: State<'_, AppState>) -> Result<Vec<HelperHost>, AppError> {
    let config = Arc::clone(&state.config);
    run_blocking(move || Ok(HelperHosts::new(&config).list()?)).await
}

/// Takes the helper off the server of a connected connection: the programs it
/// keeps end and `~/.aterm` is deleted. The server leaves the list.
#[tauri::command]
pub async fn ssh_remove_helper(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
    host_id: HostId,
) -> Result<(), AppError> {
    state.connections.remove_helper(connection_id).await?;
    let saving = state.saves.start();
    let config = Arc::clone(&state.config);
    run_blocking(move || {
        let _saving = saving;
        Ok(HelperHosts::new(&config).forget(host_id)?)
    })
    .await
}

/// The user's answer to a question.
#[tauri::command]
pub async fn ssh_answer(
    state: State<'_, AppState>,
    question_id: u64,
    answer: SshAnswer,
) -> Result<(), AppError> {
    state.prompts.answer(question_id, answer.into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_from_the_window() {
        let answer = |json: &str| Answer::from(serde_json::from_str::<SshAnswer>(json).unwrap());
        assert_eq!(answer(r#"{"kind":"yes"}"#), Answer::Yes);
        assert_eq!(answer(r#"{"kind":"no"}"#), Answer::No);
        assert_eq!(
            answer(r#"{"kind":"secret","text":"x","remember":true}"#),
            Answer::Secret {
                secret: Secret::new("x".into()),
                remember: true
            }
        );
    }
}
