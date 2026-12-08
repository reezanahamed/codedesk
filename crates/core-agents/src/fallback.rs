//! State of an agent that doesn't report its status (OSC 7501): guessed from the
//! window title, desktop notifications, the bell and output activity.

use std::time::Instant;

use core_common::limits::{AGENT_ECHO, AGENT_QUIET};

use crate::AgentState;
use crate::registry::AgentDef;

/// Braille patterns: the usual terminal spinner.
const BRAILLE: std::ops::RangeInclusive<char> = '\u{2800}'..='\u{28ff}';

/// Something that happened in the agent's terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The user answered or sent a prompt.
    Submit,
    /// The program printed something that is not an echo.
    Output,
    /// No output for [`AGENT_QUIET`].
    Quiet,
    /// The window title says this.
    Title(AgentState),
    /// A desktop notification says this.
    Message(AgentState),
    /// The bell rang (not because of a key press).
    Bell,
}

/// The transition table. `titled`: the title tells working from ready, so
/// output and silence mean nothing.
#[must_use]
pub fn next(state: AgentState, event: Event, titled: bool) -> AgentState {
    use AgentState::{Done, Idle, Needs, Working};
    match (state, event) {
        // Not done if it never worked: the title was set at start.
        (Idle, Event::Title(Done)) => Idle,
        (Needs, Event::Submit) => Working,
        (_, Event::Submit) if !titled => Working,
        // Output while it waits for the user is a redraw, not work.
        (Done, Event::Output) if !titled => Working,
        (Working, Event::Quiet) if !titled => Done,
        (_, Event::Title(to) | Event::Message(to)) => to,
        (Working | Done, Event::Bell) => Needs,
        (same, _) => same,
    }
}

/// What a title says about an agent's state, if anything.
#[must_use]
pub fn title_state(agent: &AgentDef, title: &str) -> Option<AgentState> {
    let rules = &agent.title;
    let first = title.trim_start().chars().next()?;
    if rules.needs.iter().any(|text| title.contains(text)) {
        Some(AgentState::Needs)
    } else if BRAILLE.contains(&first) || rules.working.contains(&first) {
        Some(AgentState::Working)
    } else if rules.ready.contains(&first) || rules.other_is_ready {
        Some(AgentState::Done)
    } else {
        None
    }
}

/// What a desktop notification says about an agent's state.
#[must_use]
pub fn message_state(agent: &AgentDef, text: &str) -> AgentState {
    let rules = &agent.messages;
    if rules.contains.iter().any(|part| text.contains(part)) {
        rules.matched
    } else {
        rules.other
    }
}

/// Keys typed by the user, not a reply or report of the terminal itself (focus
/// change, mouse, arrow keys — they all start with ESC).
#[must_use]
pub fn is_typing(input: &[u8]) -> bool {
    input.first().is_some_and(|&byte| byte != 0x1b) || is_paste(input)
}

/// Sent by the terminal itself, not by a key: a focus change, the mouse, or an
/// answer to the program's question (colors, cursor place, device kind).
fn is_terminal_report(input: &[u8]) -> bool {
    const OWN_PREFIXES: &[&[u8]] = &[
        b"\x1b]",  // OSC answer (colors)
        b"\x1bP",  // DCS answer
        b"\x1b_",  // APC answer
        b"\x1b[<", // mouse (SGR)
        b"\x1b[M", // mouse (X10)
        b"\x1b[?", // device / mode answers
        b"\x1b[>", // device answer
    ];
    const FOCUS: &[&[u8]] = &[b"\x1b[I", b"\x1b[O"];
    if FOCUS.contains(&input) || OWN_PREFIXES.iter().any(|own| input.starts_with(own)) {
        return true;
    }
    // Cursor place `ESC [ 12;40 R`, status `ESC [ 0 n`, window size `ESC [ 8;24;80 t`.
    input.strip_prefix(b"\x1b[").is_some_and(|rest| {
        let (last, middle) = rest.split_last().unwrap_or((&0, &[]));
        matches!(last, b'R' | b'n' | b't')
            && !middle.is_empty()
            && middle
                .iter()
                .all(|byte| byte.is_ascii_digit() || *byte == b';')
    })
}

fn is_paste(input: &[u8]) -> bool {
    input.starts_with(b"\x1b[200~")
}

/// The guessed state of one run of an agent.
#[derive(Debug)]
pub struct Fallback {
    state: AgentState,
    titled: bool,
    message: Option<String>,
    last_input: Option<Instant>,
    last_output: Option<Instant>,
}

impl Default for Fallback {
    fn default() -> Self {
        Self {
            state: AgentState::Idle,
            titled: false,
            message: None,
            last_input: None,
            last_output: None,
        }
    }
}

impl Fallback {
    /// The guess.
    #[must_use]
    pub fn state(&self) -> AgentState {
        self.state
    }

    /// Text of the notification that said "needs you".
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    fn apply(&mut self, event: Event) {
        self.state = next(self.state, event, self.titled);
        if self.state != AgentState::Needs {
            self.message = None;
        }
    }

    /// Bytes were sent to the program.
    pub fn input(&mut self, data: &[u8], now: Instant) {
        if is_terminal_report(data) {
            return;
        }
        self.last_input = Some(now);
        // A single key answers a question; a prompt needs Enter.
        let answers = self.state == AgentState::Needs || data.contains(&b'\r');
        if is_typing(data) && answers && !is_paste(data) {
            self.last_output = Some(now);
            self.apply(Event::Submit);
        }
    }

    /// The program printed something.
    pub fn output(&mut self, now: Instant) {
        self.last_output = Some(now);
        if !self.soon_after_input(now) {
            self.apply(Event::Output);
        }
    }

    /// Time passed.
    pub fn tick(&mut self, now: Instant) {
        if self
            .last_output
            .is_some_and(|last| now.saturating_duration_since(last) >= AGENT_QUIET)
        {
            self.apply(Event::Quiet);
        }
    }

    /// The program set the window title.
    pub fn title(&mut self, agent: &AgentDef, title: &str) {
        if let Some(state) = title_state(agent, title) {
            self.titled = true;
            self.apply(Event::Title(state));
        }
    }

    /// The program asked for a desktop notification (`text` is already clean).
    pub fn notification(&mut self, agent: &AgentDef, text: &str) {
        self.apply(Event::Message(message_state(agent, text)));
        if self.state == AgentState::Needs {
            self.message = Some(text.to_owned());
        }
    }

    /// The bell rang.
    pub fn bell(&mut self, now: Instant) {
        if !self.soon_after_input(now) {
            self.apply(Event::Bell);
        }
    }

    fn soon_after_input(&self, now: Instant) -> bool {
        self.last_input
            .is_some_and(|last| now.saturating_duration_since(last) < AGENT_ECHO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::by_program;
    use AgentState::{Done, Idle, Needs, Working};
    use std::time::Duration;

    #[test]
    fn transition_table() {
        let table = [
            // state, event, titled → next
            (Idle, Event::Submit, false, Working),
            (Idle, Event::Output, false, Idle),
            (Idle, Event::Bell, false, Idle),
            (Idle, Event::Title(Done), true, Idle),
            (Idle, Event::Title(Working), true, Working),
            (Working, Event::Output, false, Working),
            (Working, Event::Quiet, false, Done),
            (Working, Event::Quiet, true, Working),
            (Working, Event::Bell, false, Needs),
            (Working, Event::Message(Needs), false, Needs),
            (Working, Event::Message(Done), false, Done),
            (Working, Event::Title(Done), true, Done),
            (Needs, Event::Output, false, Needs),
            (Needs, Event::Quiet, false, Needs),
            (Needs, Event::Submit, false, Working),
            (Needs, Event::Submit, true, Working),
            (Needs, Event::Title(Working), true, Working),
            (Done, Event::Output, false, Working),
            (Done, Event::Output, true, Done),
            (Done, Event::Submit, false, Working),
            (Done, Event::Submit, true, Done),
            (Done, Event::Bell, false, Needs),
        ];
        for (state, event, titled, expected) in table {
            assert_eq!(
                next(state, event, titled),
                expected,
                "{state:?} + {event:?} (titled: {titled})"
            );
        }
    }

    #[test]
    fn titles_of_each_agent() {
        let state = |agent, title| title_state(by_program(agent).unwrap(), title);
        assert_eq!(state("codex", "⠙ shop"), Some(Working));
        assert_eq!(state("codex", "[ ! ] Action Required shop"), Some(Needs));
        assert_eq!(state("codex", "shop"), Some(Done));
        assert_eq!(state("gemini", "✦ Working… (shop)"), Some(Working));
        assert_eq!(state("gemini", "✋ Action Required (shop)"), Some(Needs));
        assert_eq!(state("gemini", "◇ Ready (shop)"), Some(Done));
        assert_eq!(state("claude", "⠂ Fix login"), Some(Working));
        assert_eq!(state("claude", "✳ Fix login"), Some(Done));
        assert_eq!(state("claude", "me@laptop: ~"), None);
        assert_eq!(state("aider", "aider"), None);
        assert_eq!(state("codex", ""), None);
    }

    #[test]
    fn notifications_of_each_agent() {
        let state = |agent, text| message_state(by_program(agent).unwrap(), text);
        assert_eq!(state("codex", "Approval requested: go test"), Needs);
        assert_eq!(state("codex", "I fixed the login bug."), Done);
        assert_eq!(state("claude", "Claude is waiting for your input"), Done);
        assert_eq!(state("claude", "Claude needs your permission"), Needs);
        assert_eq!(state("opencode", "anything"), Needs);
    }

    #[test]
    fn output_activity_means_working_until_quiet() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut agent = Fallback::default();
        agent.output(at(0)); // Start screen.
        agent.input(b"h", at(100));
        agent.output(at(110)); // Echo.
        assert_eq!(agent.state(), Idle);
        agent.input(b"\r", at(200));
        assert_eq!(agent.state(), Working);
        agent.output(at(2000));
        agent.tick(at(4000));
        assert_eq!(agent.state(), Working);
        agent.tick(at(5000));
        assert_eq!(agent.state(), Done);
        // Typing the next prompt is not work.
        agent.input(b"a", at(6000));
        agent.output(at(6010));
        assert_eq!(agent.state(), Done);
        // A bell right after a key is about the key.
        agent.bell(at(6100));
        assert_eq!(agent.state(), Done);
        agent.bell(at(9000));
        assert_eq!(agent.state(), Needs);
    }

    #[test]
    fn only_real_keys_answer_a_question() {
        let start = Instant::now();
        let mut agent = Fallback::default();
        let codex = by_program("codex").unwrap();
        agent.notification(codex, "Approval requested: rm x");
        assert_eq!(agent.message(), Some("Approval requested: rm x"));
        agent.input(b"\x1b[I", start); // Focus came back.
        agent.input(b"\x1b[B", start); // Arrow key.
        assert_eq!(agent.state(), Needs);
        agent.input(b"y", start);
        assert_eq!(agent.state(), Working);
        assert_eq!(agent.message(), None);
    }

    /// Opencode or aider with mouse / focus reports: their bell still counts.
    #[test]
    fn terminal_reports_are_not_input() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for report in [
            &b"\x1b[I"[..],
            b"\x1b[<35;10;5M",
            b"\x1b]11;rgb:0000/0000/0000\x1b\\",
            b"\x1b[12;40R",
            b"\x1b[?62;22c",
        ] {
            let mut agent = Fallback::default();
            agent.input(b"\r", at(0));
            agent.output(at(1000));
            agent.input(report, at(2000));
            agent.bell(at(2010));
            assert_eq!(agent.state(), Needs, "{report:?}");
        }
        // Keys that start with ESC are still keys.
        assert!(!is_terminal_report(b"\x1b[B"));
        assert!(!is_terminal_report(b"\x1b"));
        assert!(!is_terminal_report(b"\x1b[3~"));
    }
}
