//! The agent state of one terminal session: puts together the foreground
//! program, the reports and the fallback signals.

use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use core_common::{SessionId, unix_ms};
use serde::{Deserialize, Serialize};

use crate::fallback::{Fallback, is_typing};
use crate::not_found::NotFoundScanner;
use crate::registry::{self, AgentDef, SETUP_AGENT, SETUP_APP};
use crate::status::{Records, parse_report};
use crate::{AgentState, NeedKind};
use core_common::text::clean_line;

/// A point in time, for timers and for comparing with file times.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    /// Never goes back.
    pub at: Instant,
    /// Unix time in ms.
    pub unix_ms: u64,
}

impl Moment {
    /// Now.
    #[must_use]
    pub fn now() -> Self {
        Self {
            at: Instant::now(),
            unix_ms: unix_ms(SystemTime::now()),
        }
    }
}

/// An escape sequence the renderer saw in a terminal's output.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AgentSignal {
    /// OSC 7501; the text after `7501;`.
    Status {
        /// `key=value:…`
        payload: String,
    },
    /// OSC 0 / 2.
    Title {
        /// The title.
        text: String,
    },
    /// OSC 9 / 777.
    Notification {
        /// Its text.
        text: String,
    },
    /// BEL.
    Bell,
    /// OSC 133;A.
    PromptStart,
    /// RIS (`reset`).
    Reset,
}

/// What the UI shows for a tab (payload of `agent://state`, plus the session id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    /// The agent's id; `null` for a plain shell.
    pub agent: Option<&'static str>,
    /// What it does.
    pub state: AgentState,
    /// For `needs`: what kind of help, if it said so.
    pub kind: Option<NeedKind>,
    /// For `needs`: the agent's own words (cleaned, still untrusted text).
    pub message: Option<String>,
}

impl AgentStatus {
    /// A plain shell.
    pub const SHELL: Self = Self {
        agent: None,
        state: AgentState::Shell,
        kind: None,
        message: None,
    };
}

/// Who is in the terminal's foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Foreground {
    /// Can't be found (servers) or not known yet.
    Unknown,
    /// The session's own shell.
    Shell,
    /// A known agent.
    Agent(&'static AgentDef),
    /// Another program. It may contain an agent: `ssh`, `tmux`, `npx`…
    Other,
}

/// See the module docs.
#[derive(Debug)]
pub(crate) struct Session {
    pub(crate) id: SessionId,
    /// The tab's folder on this computer; `None` for server tabs.
    pub(crate) root: Option<PathBuf>,
    /// Runs the install script ([`crate::setup`]) and has not been used since.
    setup: bool,
    foreground: Foreground,
    /// The last foreground that was not [`Foreground::Unknown`]: a program that just
    /// ended can't be found for a moment.
    last_seen: Foreground,
    records: Records,
    /// The running agent reports its status: guesses don't count.
    reports: bool,
    fallback: Fallback,
    /// How the last agent ended, until the user goes on.
    ended: Option<(&'static AgentDef, AgentState)>,
    pub(crate) scanner: NotFoundScanner,
}

impl Session {
    pub(crate) fn new(id: SessionId, root: Option<PathBuf>, setup: bool) -> Self {
        Self {
            id,
            root,
            setup,
            foreground: Foreground::Unknown,
            last_seen: Foreground::Unknown,
            records: Records::default(),
            reports: false,
            fallback: Fallback::default(),
            ended: None,
            scanner: NotFoundScanner::default(),
        }
    }

    /// The install script runs and has reported.
    fn installing(&self) -> bool {
        self.setup && self.records.app() == Some(SETUP_APP)
    }

    /// The agent that runs now.
    fn agent(&self) -> Option<&'static AgentDef> {
        if self.installing() {
            return Some(&SETUP_AGENT);
        }
        match self.foreground {
            Foreground::Agent(agent) => Some(agent),
            // A report at the shell prompt is old, or printed by `cat`.
            Foreground::Shell => None,
            Foreground::Other | Foreground::Unknown => {
                self.records.app().and_then(registry::by_app)
            }
        }
    }

    /// What the user types goes to the shell (servers: can't be found, so maybe).
    fn at_prompt(&self) -> bool {
        matches!(self.foreground, Foreground::Shell | Foreground::Unknown)
    }

    pub(crate) fn status(&self) -> AgentStatus {
        let Some(agent) = self.agent() else {
            return self
                .ended
                .map_or(AgentStatus::SHELL, |(agent, state)| AgentStatus {
                    agent: Some(agent.id),
                    state,
                    kind: None,
                    message: None,
                });
        };
        let (state, kind, message) = match self.records.summary() {
            Some(summary) => (summary.state, summary.kind, summary.msg),
            None if self.reports => (AgentState::Idle, None, None),
            None => (self.fallback.state(), None, self.fallback.message()),
        };
        let needs = state == AgentState::Needs;
        AgentStatus {
            agent: Some(agent.id),
            state,
            kind,
            message: message.filter(|_| needs).and_then(clean_line),
        }
    }

    /// The agent that may be changing files now.
    pub(crate) fn working_agent(&self) -> Option<&'static str> {
        let working = self.records.any_working() || self.status().state == AgentState::Working;
        self.agent()
            .filter(|agent| working && agent.id != SETUP_AGENT.id)
            .map(|agent| agent.id)
    }

    /// The program in front changed; `None` = can't be found.
    pub(crate) fn foreground(&mut self, program: Option<(&str, bool)>) {
        let next = match program {
            None => Foreground::Unknown,
            Some((_, true)) => Foreground::Shell,
            Some((name, false)) => {
                registry::by_program(name).map_or(Foreground::Other, Foreground::Agent)
            }
        };
        if next == self.foreground {
            return;
        }
        let before = self.last_seen;
        if next == Foreground::Unknown || next == before {
            // A gap, or back after one: nothing changed yet.
            self.foreground = next;
            return;
        }
        let was_running = matches!(before, Foreground::Agent(_) | Foreground::Other);
        // The install script's own steps (`sh`, the login shell check) are not its end.
        if next == Foreground::Shell && was_running && !self.installing() {
            // Still sees the program that left.
            self.foreground = before;
            self.agent_left();
        }
        self.foreground = next;
        self.last_seen = next;
        match next {
            Foreground::Agent(agent) => self.agent_came(agent),
            Foreground::Other => self.scanner.disarm(),
            Foreground::Shell | Foreground::Unknown => {}
        }
    }

    fn agent_came(&mut self, agent: &'static AgentDef) {
        self.ended = None;
        // The agent can report before we see its name, so its own records stay;
        // others are old, or were printed by `cat` / `printf`.
        let its_own = self.records.app().and_then(registry::by_app) == Some(agent);
        if !its_own && !self.installing() {
            self.records.clear();
        }
        self.reports = !self.records.is_empty();
        self.fallback = Fallback::default();
        self.scanner.disarm();
    }

    fn agent_left(&mut self) {
        let state = self.status().state;
        self.ended = self.agent().and_then(|agent| match state {
            // It was busy until the end: a one-shot run.
            AgentState::Working | AgentState::Done => Some((agent, AgentState::Done)),
            AgentState::Error => Some((agent, AgentState::Error)),
            AgentState::Idle | AgentState::Needs | AgentState::Shell => None,
        });
        self.records.clear();
        self.reports = false;
        self.fallback = Fallback::default();
    }

    pub(crate) fn input(&mut self, data: &[u8], now: Instant) {
        if self.agent().is_some() {
            self.fallback.input(data, now);
        } else if self.at_prompt() {
            self.scanner.input(data, now);
        }
        if !is_typing(data) {
            return;
        }
        // The user goes on: the old result is seen.
        self.ended = None;
        // Keys typed before the script's first report don't end it.
        if self.installing() && self.status().state != AgentState::Working {
            self.setup = false;
            self.records.clear();
        }
    }

    /// Returns the agent a shell says is not installed.
    pub(crate) fn output(&mut self, data: &[u8], now: Instant) -> Option<&'static str> {
        if self.agent().is_some() {
            self.fallback.output(now);
            return None;
        }
        if !self.at_prompt() {
            return None;
        }
        self.scanner.output(data, now)
    }

    pub(crate) fn tick(&mut self, now: Instant) {
        self.fallback.tick(now);
    }

    pub(crate) fn signal(&mut self, signal: &AgentSignal, now: Instant) {
        let agent = self.agent();
        match signal {
            AgentSignal::Status { payload } => {
                if let Some(report) = parse_report(payload) {
                    self.records.apply(report);
                    self.reports = true;
                }
            }
            AgentSignal::Title { text } => {
                if let Some(agent) = agent {
                    self.fallback.title(agent, text);
                }
            }
            AgentSignal::Notification { text } => {
                if let (Some(agent), Some(text)) = (agent, clean_line(text)) {
                    self.fallback.notification(agent, &text);
                }
            }
            AgentSignal::Bell => self.fallback.bell(now),
            AgentSignal::PromptStart => self.records.prompt_started(),
            AgentSignal::Reset => self.records.clear(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentState::{Done, Error, Idle, Needs, Shell, Working};

    fn session() -> Session {
        let mut session = Session::new(SessionId::new(), None, false);
        session.foreground(Some(("bash", true)));
        session
    }

    fn report(session: &mut Session, payload: &str) {
        let payload = payload.to_owned();
        session.signal(&AgentSignal::Status { payload }, Instant::now());
    }

    fn state(session: &Session) -> AgentState {
        session.status().state
    }

    #[test]
    fn follows_the_reports_of_a_whole_claude_run() {
        let mut s = session();
        assert_eq!(s.status(), AgentStatus::SHELL);
        s.foreground(Some(("claude", false)));
        assert_eq!(state(&s), Idle);
        report(
            &mut s,
            "state=blocked:app=claude-code:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=",
        );
        let status = s.status();
        assert_eq!(status.agent, Some("claude"));
        assert_eq!(status.state, Needs);
        assert_eq!(status.kind, Some(NeedKind::Permission));
        assert_eq!(status.message.as_deref(), Some("trust this folder"));
        report(&mut s, "state=working:app=claude-code:msg=SGk=");
        assert_eq!((state(&s), s.status().message), (Working, None));
        assert_eq!(s.working_agent(), Some("claude"));
        // Guesses don't count any more.
        s.signal(&AgentSignal::Bell, Instant::now());
        assert_eq!(state(&s), Working);
        report(&mut s, "state=done:app=claude-code");
        assert_eq!((state(&s), s.working_agent()), (Done, None));
        report(&mut s, "state=clear");
        assert_eq!(state(&s), Idle);
        s.foreground(Some(("bash", true)));
        assert_eq!(s.status(), AgentStatus::SHELL);
    }

    #[test]
    fn a_report_can_arrive_before_the_program_is_seen() {
        let mut s = session();
        report(&mut s, "state=working:app=codex");
        assert_eq!(state(&s), Shell, "at the prompt: could be `cat`");
        // Right after fork the program can have a wrong name for a moment.
        s.foreground(Some(("bash", false)));
        s.foreground(Some(("codex", false)));
        assert_eq!(state(&s), Working);
    }

    #[test]
    fn agents_inside_other_programs_and_on_servers() {
        let mut s = session();
        s.foreground(Some(("ssh", false)));
        assert_eq!(state(&s), Shell);
        report(&mut s, "state=working:app=claude-code");
        assert_eq!(s.status().agent, Some("claude"));
        report(&mut s, "state=blocked:app=brew");
        assert_eq!(state(&s), Shell, "not an agent");
        report(&mut s, "state=blocked:app=claude-code");
        s.signal(&AgentSignal::PromptStart, Instant::now());
        assert_eq!(state(&s), Shell);

        let mut remote = Session::new(SessionId::new(), None, false);
        report(&mut remote, "state=working:app=codex");
        assert_eq!(state(&remote), Working);
    }

    #[test]
    fn how_an_agent_ended_stays_until_the_user_goes_on() {
        for (last, expected) in [
            ("state=working", Done),
            ("state=done", Done),
            ("state=error", Error),
            ("state=blocked", Shell),
            ("state=idle", Shell),
        ] {
            let mut s = session();
            s.foreground(Some(("codex", false)));
            report(&mut s, last);
            s.foreground(Some(("bash", true)));
            assert_eq!(state(&s), expected, "{last}");
            s.input(b"\x1b[I", Instant::now());
            assert_eq!(state(&s), expected, "focus is not typing");
            s.input(b"l", Instant::now());
            assert_eq!(state(&s), Shell);
        }
    }

    #[test]
    fn uses_title_notification_and_output_without_reports() {
        let now = Instant::now();
        let mut s = session();
        s.foreground(Some(("gemini", false)));
        let title = |text: &str| AgentSignal::Title { text: text.into() };
        s.signal(&title("◇ Ready (shop)"), now);
        assert_eq!(state(&s), Idle);
        s.signal(&title("✦ Working… (shop)"), now);
        assert_eq!(state(&s), Working);
        s.signal(
            &AgentSignal::Notification {
                text: "Action\u{7} required".into(),
            },
            now,
        );
        assert_eq!(s.status().message.as_deref(), Some("Action required"));
        s.foreground(Some(("bash", true)));
        s.foreground(Some(("gemini", false)));
        assert_eq!(state(&s), Idle, "a new run starts fresh");
    }

    #[test]
    fn finds_missing_agents_only_at_the_shell() {
        let now = Instant::now();
        let text = b"bash: gemini: command not found\r\n";
        let mut s = session();
        s.input(b"gemini\r", now);
        assert_eq!(s.output(text, now), Some("gemini"));
        s.input(b"claude\r", now);
        s.foreground(Some(("claude", false)));
        s.input(b"hi\r", now);
        assert_eq!(s.output(text, now), None);
    }

    #[test]
    fn the_install_tab_shows_progress_until_used() {
        let now = Instant::now();
        let mut s = Session::new(SessionId::new(), None, true);
        s.foreground(Some(("sh", true)));
        report(&mut s, "state=working:app=codedesk-setup");
        assert_eq!((s.status().agent, state(&s)), (Some("install"), Working));
        assert_eq!(s.working_agent(), None);
        s.input(b"y", now); // Answers the installer.
        assert_eq!(state(&s), Working);
        report(&mut s, "state=done:app=codedesk-setup");
        assert_eq!(state(&s), Done);
        s.input(b"c", now);
        assert_eq!(s.status(), AgentStatus::SHELL);

        // Any other tab: the same report means nothing.
        let mut other = session();
        report(&mut other, "state=working:app=codedesk-setup");
        assert_eq!(state(&other), Shell);
    }

    /// When an agent quits, its program can't be found for a moment.
    #[test]
    fn an_agent_that_ends_during_a_gap_still_ends() {
        let mut s = session();
        s.foreground(Some(("codex", false)));
        report(&mut s, "state=working:app=codex");
        s.foreground(None);
        s.foreground(Some(("bash", true)));
        assert_eq!((s.status().agent, state(&s)), (Some("codex"), Done));
        s.input(b"l", Instant::now());
        s.foreground(Some(("gemini", false)));
        assert_eq!(state(&s), Idle, "codex's records are gone");

        // A gap while the agent still runs changes nothing.
        let title = AgentSignal::Title {
            text: "✦ Working… (shop)".into(),
        };
        s.signal(&title, Instant::now());
        s.foreground(None);
        s.foreground(Some(("gemini", false)));
        assert_eq!(state(&s), Working);
    }

    #[test]
    fn a_new_agent_ignores_reports_of_other_programs() {
        let mut s = session();
        // Printed at the prompt (`cat` of a log); a result survives the next prompt.
        report(&mut s, "state=done:app=claude-code");
        s.signal(&AgentSignal::PromptStart, Instant::now());
        s.foreground(Some(("gemini", false)));
        assert_eq!(state(&s), Idle, "gemini never reports: guesses count");
        let title = AgentSignal::Title {
            text: "✦ Working… (shop)".into(),
        };
        s.signal(&title, Instant::now());
        assert_eq!(state(&s), Working);
    }

    #[test]
    fn the_install_scripts_own_steps_are_not_its_end() {
        let mut s = Session::new(SessionId::new(), None, true);
        s.foreground(Some(("sh", true)));
        report(&mut s, "state=working:app=codedesk-setup");
        // The install command, an agent's own installer, the login shell check.
        for program in [
            ("npm", false),
            ("sh", true),
            ("claude", false),
            ("bash", true),
        ] {
            s.foreground(Some(program));
            assert_eq!((s.status().agent, state(&s)), (Some("install"), Working));
        }
        report(&mut s, "state=error:app=codedesk-setup");
        assert_eq!(state(&s), Error);
    }

    #[test]
    fn keys_before_the_install_reports_do_not_end_it() {
        let mut s = Session::new(SessionId::new(), None, true);
        s.foreground(Some(("bash", true)));
        s.input(b"x\r", Instant::now()); // The login shell is still starting.
        report(&mut s, "state=working:app=codedesk-setup");
        assert_eq!((s.status().agent, state(&s)), (Some("install"), Working));
    }

    #[test]
    fn missing_agents_inside_ssh_are_not_this_computers() {
        let now = Instant::now();
        let text = b"bash: gemini: command not found\r\n";
        let mut s = session();
        s.input(b"ssh shop\r", now);
        s.foreground(Some(("ssh", false)));
        s.input(b"gemini\r", now);
        assert_eq!(s.output(text, now), None);
        // Back home.
        s.foreground(Some(("bash", true)));
        s.input(b"gemini\r", now);
        assert_eq!(s.output(text, now), Some("gemini"));
    }

    #[test]
    fn signals_come_as_tagged_json() {
        let signals: Vec<AgentSignal> = serde_json::from_str(
            r#"[{"type":"status","payload":"state=idle"},{"type":"bell"},{"type":"promptStart"}]"#,
        )
        .unwrap();
        assert_eq!(signals[1], AgentSignal::Bell);
        assert_eq!(signals[2], AgentSignal::PromptStart);
    }
}
