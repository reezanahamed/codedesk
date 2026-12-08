//! Model, effort and context size of the agents that run in the terminals now.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use core_common::SessionId;
use core_common::limits::SESSION_NAME_MAX_CHARS;
use core_common::text::clean_line_to;
use serde::Serialize;

use crate::claude_bridge::CLAUDE;
use crate::claude_context::{self, ContextList};
use crate::claude_session::ClaudeSessions;
use crate::codex::CODEX;
use crate::codex_session::CodexSessions;
use crate::codex_turn::{CodexReport, CodexTab};
use crate::error::UsageError;

/// What the status bar shows for one terminal.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    /// The terminal.
    pub session_id: SessionId,
    /// Agent id (`claude`, `codex`).
    pub agent: &'static str,
    /// The agent's session was found. `false`: the rest is empty.
    pub found: bool,
    /// What the agent is set to and how full its context is.
    #[serde(flatten)]
    pub details: SessionDetails,
}

/// Every value can be missing (not chosen, or no reply yet).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetails {
    /// Name of the model.
    pub model: Option<String>,
    /// Effort level.
    pub effort: Option<String>,
    /// How full the context is, as the agent itself counts it (0–100).
    pub used_percent: Option<f64>,
    /// Tokens in the context.
    pub used_tokens: Option<u64>,
    /// Size of the context window in tokens.
    pub window_tokens: Option<u64>,
}

/// The program in front of a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terminal {
    /// The terminal.
    pub session_id: SessionId,
    /// Id of the agent in front; `None` = another program.
    pub agent: Option<&'static str>,
    /// Process id of that program.
    pub pid: u32,
    /// The terminal's own shell is in front: no agent runs.
    pub is_shell: bool,
}

/// Receives the infos of all terminals with an agent. Called with a lock held:
/// must be quick and must not call the service.
pub type SessionInfoSink = Box<dyn Fn(&[SessionInfo]) + Send + Sync>;

#[derive(Debug)]
struct State {
    claude: ClaudeSessions,
    codex: CodexSessions,
    /// Codex session ids (or the start of one) from window titles.
    codex_ids: HashMap<SessionId, String>,
    /// What codex reported in each terminal.
    codex_tabs: HashMap<SessionId, CodexTab>,
    /// Process id of the agent that was in front last. It can be suspended now.
    agents: HashMap<SessionId, u32>,
    /// Last infos given to the sink.
    sent: Vec<SessionInfo>,
}

impl State {
    /// An agent is in front of a terminal.
    fn agent_in_front(&mut self, terminal: &Terminal) {
        let before = self.agents.insert(terminal.session_id, terminal.pid);
        if before != Some(terminal.pid)
            && let Some(tab) = self.codex_tabs.get_mut(&terminal.session_id)
        {
            tab.new_process();
        }
    }

    /// The shell is in front. Unless the agent is only suspended (Ctrl+Z), the next
    /// one must not start with its numbers.
    fn shell_in_front(&mut self, session_id: SessionId) {
        if self
            .agents
            .get(&session_id)
            .copied()
            .is_some_and(is_running)
        {
            return;
        }
        self.agents.remove(&session_id);
        self.claude.forget(session_id);
        self.codex_tabs.remove(&session_id);
        self.codex_ids.remove(&session_id);
    }
}

#[cfg(target_os = "linux")]
fn is_running(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// Other systems: v2. A suspended agent counts as ended there.
#[cfg(not(target_os = "linux"))]
fn is_running(_pid: u32) -> bool {
    false
}

/// Finds the agent session of every terminal. Methods read files: call them off
/// the UI thread.
pub struct SessionInfoService {
    state: Mutex<State>,
    /// Held while a hidden `claude` runs: one at a time.
    context: Mutex<()>,
    sink: SessionInfoSink,
}

impl std::fmt::Debug for SessionInfoService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionInfoService").finish_non_exhaustive()
    }
}

impl SessionInfoService {
    /// `claude_sessions`: where the status line helper saves
    /// ([`crate::ClaudeBridge::sessions_dir`]). `codex_home`: Codex's folder.
    #[must_use]
    pub fn new(
        claude_sessions: PathBuf,
        codex_home: &std::path::Path,
        sink: SessionInfoSink,
    ) -> Self {
        Self {
            state: Mutex::new(State {
                claude: ClaudeSessions::new(claude_sessions),
                codex: CodexSessions::new(codex_home),
                codex_ids: HashMap::new(),
                codex_tabs: HashMap::new(),
                agents: HashMap::new(),
                sent: Vec::new(),
            }),
            context: Mutex::new(()),
            sink,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A program set the terminal's title. Codex can show its session id there. Not
    /// for titles of the shell: they say nothing about a suspended codex.
    pub fn title(&self, session_id: SessionId, title: &str) {
        let state = &mut *self.lock();
        if let Some(tab) = state.codex_tabs.get_mut(&session_id) {
            tab.title(title);
        }
        let ids = &mut state.codex_ids;
        match crate::codex_session::id_in_title(title) {
            Some(id) => ids.insert(session_id, id.to_owned()),
            None => ids.remove(&session_id),
        };
    }

    /// Codex reported its state to the terminal at `now_ms` (Unix ms).
    pub fn codex_report(&self, session_id: SessionId, report: CodexReport, now_ms: u64) {
        let mut state = self.lock();
        let tab = state.codex_tabs.entry(session_id).or_default();
        tab.report(report, now_ms);
    }

    /// The infos found last.
    #[must_use]
    pub fn get(&self) -> Vec<SessionInfo> {
        self.lock().sent.clone()
    }

    /// Looks at the `terminals` whose program is known; the sink is only called when
    /// something changed. `open`: all running terminals. One that is only missing in
    /// `terminals` (its program couldn't be found this time) keeps its data.
    pub fn poll(&self, open: &[SessionId], terminals: &[Terminal]) {
        let mut state = self.lock();
        let state = &mut *state;
        let is_open = |id: &SessionId| open.contains(id);
        state.codex_ids.retain(|id, _| is_open(id));
        state.codex_tabs.retain(|id, _| is_open(id));
        state.agents.retain(|id, _| is_open(id));
        let mut infos: Vec<SessionInfo> = Vec::new();
        for terminal in terminals {
            let session_id = terminal.session_id;
            if terminal.agent.is_some() {
                state.agent_in_front(terminal);
            }
            let (agent, details) = match terminal.agent {
                Some(CLAUDE) => (CLAUDE, state.claude.details(session_id)),
                Some(CODEX) => {
                    let id = state.codex_ids.get(&session_id).map(String::as_str);
                    (
                        CODEX,
                        state.codex.details(
                            id,
                            terminal.pid,
                            state.codex_tabs.get_mut(&session_id),
                        ),
                    )
                }
                _ => {
                    if terminal.is_shell {
                        state.shell_in_front(session_id);
                    }
                    continue;
                }
            };
            infos.push(SessionInfo {
                session_id,
                agent,
                found: details.is_some(),
                details: details.unwrap_or_default(),
            });
        }
        infos.sort_by_key(|info| info.session_id.to_string());
        if state.sent != infos {
            (self.sink)(&infos);
            state.sent = infos;
        }
    }

    /// The full context list of the claude with process id `pid` in a terminal.
    /// Starts a hidden `claude` (about 4 seconds).
    ///
    /// # Errors
    /// [`UsageError::Context`]: another list is being read, or this one can't be.
    pub fn claude_context(
        &self,
        session_id: SessionId,
        pid: u32,
    ) -> Result<ContextList, UsageError> {
        let Ok(_one_at_a_time) = self.context.try_lock() else {
            return Err(UsageError::Context("another list is being read".into()));
        };
        let session = self
            .lock()
            .claude
            .session(session_id)
            .ok_or_else(|| UsageError::Context("the session is not known".into()))?;
        claude_context::read(pid, &session)
    }
}

/// A name written by an agent: one clean, short line.
pub(crate) fn clean_name(name: Option<String>) -> Option<String> {
    clean_line_to(&name?, SESSION_NAME_MAX_CHARS)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::SystemTime;

    use core_common::limits::CODEX_TURN_WAIT_MS;

    use super::*;
    use crate::codex_turn::tests::session;
    use core_common::unix_ms;

    /// No process has it.
    const ENDED: u32 = u32::MAX;

    struct Setup {
        dir: tempfile::TempDir,
        service: SessionInfoService,
        id: SessionId,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let service =
                SessionInfoService::new(dir.path().to_path_buf(), dir.path(), Box::new(|_| {}));
            Self {
                dir,
                service,
                id: SessionId::new(),
            }
        }

        /// Is the agent's session found when process `pid` is in front?
        fn found(&self, agent: &'static str, pid: u32) -> bool {
            self.look(Some(agent), pid);
            self.service.get()[0].found
        }

        fn look(&self, agent: Option<&'static str>, pid: u32) {
            let terminal = Terminal {
                session_id: self.id,
                agent,
                pid,
                is_shell: agent.is_none(),
            };
            self.service.poll(&[self.id], &[terminal]);
        }

        /// A codex turn that started long enough ago to be matched.
        fn codex_turn(&self) {
            let turn = unix_ms(SystemTime::now()) - CODEX_TURN_WAIT_MS;
            let sessions = self.dir.path().join("sessions");
            session(&sessions, "a", "codex-tui", "null", &[turn]);
            self.service.title(self.id, "work");
            self.service
                .codex_report(self.id, CodexReport::Working, turn);
            self.service
                .codex_report(self.id, CodexReport::Done, turn + 1);
        }

        fn claude_file(&self) {
            let text = r#"{"session":"a","model":"Opus"}"#;
            std::fs::write(self.dir.path().join(self.id.to_string()), text).unwrap();
        }
    }

    #[test]
    fn a_codex_started_again_between_two_looks_has_no_old_numbers() {
        let setup = Setup::new();
        setup.codex_turn();
        assert!(setup.found(CODEX, ENDED));
        // Its start: a title and "working", "idle".
        let now = unix_ms(SystemTime::now());
        setup.service.title(setup.id, "work");
        for report in [CodexReport::Working, CodexReport::Idle] {
            setup.service.codex_report(setup.id, report, now);
        }
        assert!(!setup.found(CODEX, ENDED - 1));
    }

    #[test]
    fn a_first_turn_before_the_first_look_still_counts() {
        let setup = Setup::new();
        assert!(!setup.found(CODEX, ENDED));
        setup.codex_turn();
        assert!(setup.found(CODEX, ENDED - 1));
    }

    #[test]
    fn one_failed_look_at_the_program_keeps_the_numbers() {
        let setup = Setup::new();
        setup.codex_turn();
        assert!(setup.found(CODEX, ENDED));
        setup.service.poll(&[setup.id], &[]);
        assert!(setup.found(CODEX, ENDED));
        // The terminal is closed.
        setup.service.poll(&[], &[]);
        assert!(!setup.found(CODEX, ENDED));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_suspended_agent_keeps_its_numbers_until_it_ends() {
        for agent in [CLAUDE, CODEX] {
            let setup = Setup::new();
            let mut running = std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap();
            let pid = running.id();
            setup.claude_file();
            setup.codex_turn();
            assert!(setup.found(agent, pid));
            // Ctrl+Z, then `fg`.
            setup.look(None, ENDED);
            assert!(setup.service.get().is_empty());
            let after_fg = setup.found(agent, pid);
            setup.look(None, ENDED);
            running.kill().unwrap();
            running.wait().unwrap();
            assert!(after_fg, "{agent}");
            setup.look(None, ENDED);
            assert!(!setup.found(agent, pid), "{agent}");
        }
    }
}
