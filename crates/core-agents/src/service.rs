//! `AgentService`: the agent state of every terminal session, reported on change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use core_common::SessionId;
use core_common::limits::AGENT_SIGNALS_MAX;

use crate::activity::ActivityLog;
use crate::session::{AgentSignal, AgentStatus, Moment, Session};

/// Something the UI must know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    /// A session's agent or its state changed.
    Status(SessionId, AgentStatus),
    /// The user typed the name of an agent that isn't installed.
    NotFound(SessionId, &'static str),
}

/// Receives events in order. Called with a lock held: must be quick and must not
/// call the service.
pub type AgentSink = Box<dyn Fn(AgentEvent) + Send + Sync>;

struct Entry {
    session: Session,
    /// Last status sent.
    sent: AgentStatus,
}

#[derive(Default)]
struct State {
    sessions: HashMap<SessionId, Entry>,
    log: ActivityLog,
}

/// All sessions. Every method is cheap.
pub struct AgentService {
    state: Mutex<State>,
    sink: AgentSink,
}

impl std::fmt::Debug for AgentService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentService").finish_non_exhaustive()
    }
}

impl AgentService {
    /// A service without sessions.
    #[must_use]
    pub fn new(sink: AgentSink) -> Self {
        Self {
            state: Mutex::default(),
            sink,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `change` on a session (unknown ones are ignored) and reports the result.
    fn update(&self, id: SessionId, now: Moment, change: impl FnOnce(&mut Session)) {
        let mut state = self.lock();
        let State { sessions, log } = &mut *state;
        if let Some(entry) = sessions.get_mut(&id) {
            change(&mut entry.session);
            self.report(entry, log, now);
        }
    }

    fn report(&self, entry: &mut Entry, log: &mut ActivityLog, now: Moment) {
        let session = &entry.session;
        match (session.working_agent(), &session.root) {
            (Some(agent), Some(root)) => log.started(session.id, agent, root, now.unix_ms),
            _ => log.stopped(session.id, now.unix_ms),
        }
        let status = session.status();
        if status != entry.sent {
            entry.sent = status.clone();
            (self.sink)(AgentEvent::Status(session.id, status));
        }
    }

    /// A terminal session started in `root`. `setup`: it runs an install script.
    pub fn session_started(&self, id: SessionId, root: Option<PathBuf>, setup: bool) {
        self.lock().sessions.insert(
            id,
            Entry {
                session: Session::new(id, root, setup),
                sent: AgentStatus::SHELL,
            },
        );
    }

    /// The session ended (its tab closes or shows how it ended).
    pub fn session_ended(&self, id: SessionId, now: Moment) {
        let mut state = self.lock();
        let entry = state.sessions.remove(&id);
        state.log.stopped(id, now.unix_ms);
        if entry.is_some_and(|entry| entry.sent != AgentStatus::SHELL) {
            (self.sink)(AgentEvent::Status(id, AgentStatus::SHELL));
        }
    }

    /// The program in front changed: its name, and whether it is the session's
    /// own shell. `None` = can't be found.
    pub fn foreground(&self, id: SessionId, program: Option<(&str, bool)>, now: Moment) {
        self.update(id, now, |session| session.foreground(program));
    }

    /// Bytes were sent to the program.
    pub fn input(&self, id: SessionId, data: &[u8], now: Moment) {
        self.update(id, now, |session| session.input(data, now.at));
    }

    /// The program printed something.
    pub fn output(&self, id: SessionId, data: &[u8], now: Moment) {
        let mut missing = None;
        self.update(id, now, |session| missing = session.output(data, now.at));
        if let Some(agent) = missing {
            (self.sink)(AgentEvent::NotFound(id, agent));
        }
    }

    /// The renderer saw these escape sequences, oldest first.
    pub fn signals(&self, id: SessionId, signals: &[AgentSignal], now: Moment) {
        self.update(id, now, |session| {
            for signal in signals.iter().take(AGENT_SIGNALS_MAX) {
                session.signal(signal, now.at);
            }
        });
    }

    /// Looks for agents that went quiet. Call it regularly.
    pub fn tick(&self, now: Moment) {
        let mut state = self.lock();
        let State { sessions, log } = &mut *state;
        for entry in sessions.values_mut() {
            entry.session.tick(now.at);
            self.report(entry, log, now);
        }
    }

    /// Agents that were working above `path` when it was last changed (Unix ms).
    #[must_use]
    pub fn changed_by(&self, path: &Path, modified_ms: u64) -> Vec<&'static str> {
        self.lock().log.changed_by(path, modified_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentState;
    use core_common::limits::AGENT_QUIET;
    use std::sync::{Arc, mpsc};

    fn service() -> (AgentService, mpsc::Receiver<AgentEvent>) {
        let (sender, receiver) = mpsc::channel();
        let service = AgentService::new(Box::new(move |event| {
            let _ = sender.send(event);
        }));
        (service, receiver)
    }

    fn states(events: &mpsc::Receiver<AgentEvent>) -> Vec<(Option<&'static str>, AgentState)> {
        events
            .try_iter()
            .filter_map(|event| match event {
                AgentEvent::Status(_, status) => Some((status.agent, status.state)),
                AgentEvent::NotFound(..) => None,
            })
            .collect()
    }

    #[test]
    fn reports_each_change_once_and_attributes_files() {
        let (service, events) = service();
        let id = SessionId::new();
        let now = Moment::now();
        service.session_started(id, Some("/p/shop".into()), false);
        service.foreground(id, Some(("bash", true)), now);
        service.foreground(id, Some(("claude", false)), now);
        let working = [AgentSignal::Status {
            payload: "state=working:app=claude-code".into(),
        }];
        service.signals(id, &working, now);
        service.signals(id, &working, now);
        service.output(id, b"...", now);
        let claude = Some("claude");
        assert_eq!(
            states(&events),
            [(claude, AgentState::Idle), (claude, AgentState::Working)]
        );
        let file = Path::new("/p/shop/a.ts");
        assert_eq!(service.changed_by(file, now.unix_ms), ["claude"]);

        service.session_ended(id, now);
        assert_eq!(states(&events), [(None, AgentState::Shell)]);
        assert!(service.changed_by(file, now.unix_ms + 60_000).is_empty());
        service.signals(id, &working, now);
        assert!(states(&events).is_empty(), "an ended session is ignored");
    }

    #[test]
    fn tick_ends_the_work_of_a_quiet_agent() {
        let (service, events) = service();
        let id = SessionId::new();
        let now = Moment::now();
        service.session_started(id, None, false);
        service.foreground(id, Some(("aider", false)), now);
        service.input(id, b"fix it\r", now);
        service.tick(now);
        let later = Moment {
            at: now.at + AGENT_QUIET,
            ..now
        };
        service.tick(later);
        let aider = Some("aider");
        assert_eq!(
            states(&events),
            [
                (aider, AgentState::Idle),
                (aider, AgentState::Working),
                (aider, AgentState::Done)
            ]
        );
    }

    #[test]
    fn reports_missing_agents() {
        let (service, events) = service();
        let service = Arc::new(service);
        let id = SessionId::new();
        let now = Moment::now();
        service.session_started(id, None, false);
        service.foreground(id, Some(("bash", true)), now);
        service.input(id, b"codex\r", now);
        service.output(id, b"bash: codex: command not found\r\n", now);
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [AgentEvent::NotFound(id, "codex")]
        );
    }
}
