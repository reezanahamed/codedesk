//! App-wide state managed by Tauri (`app.manage`). Grows phase by phase
//! (watchers, connections…).

use std::sync::Arc;

use core_agents::AgentService;
use core_common::Location;
use core_config::{SettingsStore, StateStore};
use core_fs::LocalFs;
use core_git::LocalGit;
use core_pty::{LocalPty, SessionManager};
use core_ssh::ConnectionManager;
use core_usage::{SessionInfoService, UsageService};

use crate::pending::PendingWork;
use crate::ssh::{Prompts, SshFiles};
use crate::watches::{Place, Places, WatchEvents, WatchRegistry};

/// The SSH parts of [`AppState`].
#[derive(Debug)]
pub struct SshParts {
    pub connections: ConnectionManager,
    pub prompts: Arc<Prompts>,
    pub files: SshFiles,
}

/// Shared state for all commands.
#[derive(Debug)]
pub struct AppState {
    /// Layout and (later) session state, saved in `state.json`.
    pub config: Arc<StateStore>,
    /// The user's settings, saved in `settings.json`.
    pub settings: Arc<SettingsStore>,
    /// Saves to `config` that are running: quitting waits for them.
    pub saves: PendingWork,
    /// Running terminal sessions.
    pub pty: SessionManager,
    /// Connections to servers.
    pub connections: ConnectionManager,
    /// Questions the user has not answered yet while connecting.
    pub prompts: Arc<Prompts>,
    /// `~/.ssh` and the keychain.
    pub ssh_files: SshFiles,
    /// Open folders of the file panel (watches + the roots fs paths are checked against).
    pub watches: Arc<WatchRegistry>,
    /// Agent states of the terminals.
    pub agents: Arc<AgentService>,
    /// Claude and Codex limits.
    pub usage: Arc<UsageService>,
    /// Model, effort and context of the agents in the terminals.
    pub sessions: Arc<SessionInfoService>,
}

/// Files and git of a location: this computer, or the server of a connection
/// (through the connection of now, also after a reconnect).
fn places(connections: ConnectionManager) -> Places {
    let local = Place {
        fs: Arc::new(LocalFs),
        git: Arc::new(LocalGit::default()),
    };
    let runtime = tauri::async_runtime::handle().inner().clone();
    Arc::new(move |location| match location {
        Location::Local => local.clone(),
        Location::Remote { connection_id } => {
            let files = Arc::new(connections.files(connection_id, runtime.clone()));
            Place {
                fs: Arc::clone(&files) as _,
                git: files,
            }
        }
    })
}

impl AppState {
    /// Creates the app state from its already-opened parts.
    /// `events` sends watch events to the window; `agents`, `usage` and
    /// `sessions` already do so themselves.
    pub fn new(
        config: Arc<StateStore>,
        settings: Arc<SettingsStore>,
        ssh: SshParts,
        events: Arc<dyn WatchEvents>,
        agents: Arc<AgentService>,
        usage: Arc<UsageService>,
        sessions: Arc<SessionInfoService>,
    ) -> Self {
        let watches = WatchRegistry::new(places(ssh.connections.clone()), events);
        Self {
            config,
            settings,
            saves: PendingWork::default(),
            pty: SessionManager::new(Arc::new(LocalPty)),
            connections: ssh.connections,
            prompts: ssh.prompts,
            ssh_files: ssh.files,
            watches: Arc::new(watches),
            agents,
            usage,
            sessions,
        }
    }
}
