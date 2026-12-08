//! Finds a codex tab's session by time, without any setting.
//!
//! Codex reports "working" to the terminal when a turn starts, and writes
//! `task_started` with the time into its session file. Measured with codex 0.173:
//! 12–40 ms apart, also after `codex resume`. If exactly one file fits, it is the
//! tab's session. If several fit (two tabs started a turn at the same moment),
//! nothing is chosen: the next turn decides. A file known from before only stays
//! when it is one of them.
//!
//! `/new` and `/resume` are seen by the window title (`<name> | <project>`), which
//! only changes by itself while a turn runs.

use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use core_common::limits::{
    CODEX_FIRST_LINE_MAX_BYTES, CODEX_TURN_AFTER_MS, CODEX_TURN_BEFORE_MS, CODEX_TURN_GIVE_UP_MS,
    CODEX_TURN_TAIL_BYTES, CODEX_TURN_WAIT_MS,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::codex::{read_end, session_files};
use core_common::unix_ms;

/// Codex's terminal program; `codex exec` and editors have other names.
const TUI_ORIGINATOR: &str = "codex-tui";
const USER_THREAD: &str = "user";
/// Title while codex waits for a permission; says nothing about the session.
const WAITING_TITLE: &str = "Action Required";
/// The spinner in front of the title.
const SPINNER: std::ops::RangeInclusive<char> = '\u{2800}'..='\u{28ff}';
/// Between the parts of the title.
const TITLE_SEPARATOR: &str = " | ";

/// What codex reported to its terminal (OSC 7501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexReport {
    /// Ready: just started, or the user began to type the next message. It says
    /// nothing about the session.
    Idle,
    /// A turn runs.
    Working,
    /// Waits for the user in the middle of a turn.
    Blocked,
    /// A turn has ended.
    Done,
}

/// What is known about the codex in one terminal.
#[derive(Debug, Default)]
pub struct CodexTab {
    last: Option<CodexReport>,
    /// A turn started at this time (Unix ms) and wasn't looked for yet.
    turn_at_ms: Option<u64>,
    path: Option<PathBuf>,
    /// Window title without the spinner.
    title: Option<String>,
}

impl CodexTab {
    /// Codex reported `report` at `now_ms`.
    pub fn report(&mut self, report: CodexReport, now_ms: u64) {
        match report {
            // Codex starts with "working", "idle": no turn. (A turn ends with "done".)
            CodexReport::Idle if self.in_turn() => self.turn_at_ms = None,
            // After "blocked" the same turn goes on.
            CodexReport::Working if !self.in_turn() => self.turn_at_ms = Some(now_ms),
            _ => {}
        }
        self.last = Some(report);
    }

    /// Another codex runs in the terminal now. What it has reported since its start
    /// stays: its first turn can be older than the first look at it.
    pub fn new_process(&mut self) {
        self.path = None;
    }

    fn in_turn(&self) -> bool {
        matches!(self.last, Some(CodexReport::Working | CodexReport::Blocked))
    }

    /// The window title changed.
    pub fn title(&mut self, title: &str) {
        if title.contains(WAITING_TITLE) {
            return;
        }
        let title = title.trim_start_matches(|c: char| SPINNER.contains(&c) || c == ' ');
        let same_session = self.title.as_deref().is_none_or(|old| {
            // A session gets its name a moment after its first message.
            title == old
                || title
                    .strip_suffix(old)
                    .is_some_and(|name| name.ends_with(TITLE_SEPARATOR))
        });
        if !same_session && !self.in_turn() {
            // Another session: the old numbers must not stay.
            self.path = None;
            self.turn_at_ms = None;
        }
        self.title = Some(title.to_owned());
    }

    /// The tab's session file, if it is clear. `sessions`: Codex's session folder.
    pub fn session_file(&mut self, sessions: &Path, now_ms: u64) -> Option<&Path> {
        if let Some(turn) = self.turn_at_ms
            // All files that fit must be written before one is chosen.
            && now_ms >= turn + CODEX_TURN_WAIT_MS
        {
            let mut fitting = files_with_turn(sessions, turn);
            if fitting.len() == 1 {
                self.path = fitting.pop();
                self.turn_at_ms = None;
            } else if fitting.len() > 1 || now_ms > turn + CODEX_TURN_GIVE_UP_MS {
                // Not clear. The known file only stays if it can be the right one.
                self.path = self.path.take().filter(|path| fitting.contains(path));
                self.turn_at_ms = None;
            }
        }
        self.path.as_deref()
    }
}

/// Session files of terminal codexes with a turn that started at `turn_ms`.
fn files_with_turn(sessions: &Path, turn_ms: u64) -> Vec<PathBuf> {
    let earliest = SystemTime::UNIX_EPOCH
        + Duration::from_millis(turn_ms.saturating_sub(CODEX_TURN_BEFORE_MS));
    session_files(sessions)
        .into_iter()
        .filter(|(_, modified)| *modified >= earliest)
        .map(|(path, _)| path)
        .filter(|path| {
            has_turn(path, turn_ms).unwrap_or(false) && is_tui_session(path).unwrap_or(false)
        })
        .collect()
}

#[derive(Deserialize)]
struct TurnLine {
    timestamp: String,
    payload: Kind,
}

#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<String>,
}

fn has_turn(path: &Path, turn_ms: u64) -> io::Result<bool> {
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    let (_, bytes) = read_end(&mut file, size, CODEX_TURN_TAIL_BYTES)?;
    let range = turn_ms.saturating_sub(CODEX_TURN_BEFORE_MS)..=turn_ms + CODEX_TURN_AFTER_MS;
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| line.contains("\"task_started\""))
        .filter_map(|line| serde_json::from_str::<TurnLine>(line).ok())
        .filter(|line| line.payload.kind.as_deref() == Some("task_started"))
        .filter_map(|line| OffsetDateTime::parse(&line.timestamp, &Rfc3339).ok())
        .any(|at| range.contains(&unix_ms(at.into()))))
}

#[derive(Deserialize)]
struct MetaLine {
    payload: Meta,
}

#[derive(Deserialize)]
struct Meta {
    originator: Option<String>,
    thread_source: Option<serde_json::Value>,
}

/// Not `codex exec` and not a subagent.
fn is_tui_session(path: &Path) -> io::Result<bool> {
    let mut line = String::new();
    BufReader::new(fs::File::open(path)?.take(CODEX_FIRST_LINE_MAX_BYTES)).read_line(&mut line)?;
    Ok(serde_json::from_str::<MetaLine>(&line).is_ok_and(|meta| {
        meta.payload.originator.as_deref() == Some(TUI_ORIGINATOR)
            && meta
                .payload
                .thread_source
                .is_none_or(|source| source == USER_THREAD)
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// 2026-12-02T09:45:56.250Z
    const TURN: u64 = 1_796_204_756_250;

    fn at(ms: u64) -> String {
        let time = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).unwrap();
        time.format(&Rfc3339).unwrap()
    }

    /// Writes a session file into `dir` (Codex's session folder).
    pub(crate) fn session(
        dir: &Path,
        name: &str,
        originator: &str,
        source: &str,
        turns: &[u64],
    ) -> PathBuf {
        let dir = dir.join("2026/12/02");
        fs::create_dir_all(&dir).unwrap();
        let mut text = format!(
            r#"{{"timestamp":"{}","type":"session_meta","payload":{{"originator":"{originator}","thread_source":{source}}}}}"#,
            at(TURN)
        ) + "\n";
        for turn in turns {
            text += &format!(
                r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"task_started"}}}}"#,
                at(*turn)
            );
            text += "\n";
        }
        let path = dir.join(format!("rollout-{name}.jsonl"));
        fs::write(&path, text).unwrap();
        path
    }

    fn tab(turn: u64) -> CodexTab {
        let mut tab = CodexTab::default();
        tab.report(CodexReport::Idle, turn - 5000);
        tab.report(CodexReport::Working, turn);
        tab
    }

    const LATER: u64 = CODEX_TURN_WAIT_MS;

    #[test]
    fn two_tabs_in_one_folder_find_their_own_file() {
        let dir = tempfile::tempdir().unwrap();
        // As measured: the reports came 26 ms before and 40 ms before the line.
        let a = session(dir.path(), "a", "codex-tui", "\"user\"", &[TURN + 26]);
        let b = session(dir.path(), "b", "codex-tui", "\"user\"", &[TURN + 1523]);
        let (mut tab_a, mut tab_b) = (tab(TURN), tab(TURN + 1483));
        assert_eq!(
            tab_a.session_file(dir.path(), TURN + 100),
            None,
            "too early"
        );
        let now = TURN + 1483 + LATER;
        assert_eq!(tab_a.session_file(dir.path(), now), Some(a.as_path()));
        assert_eq!(tab_b.session_file(dir.path(), now), Some(b.as_path()));
    }

    #[test]
    fn turns_at_the_same_moment_are_not_guessed() {
        let dir = tempfile::tempdir().unwrap();
        let next = TURN + 60_000;
        let a = session(dir.path(), "a", "codex-tui", "null", &[TURN, next]);
        session(dir.path(), "b", "codex-tui", "null", &[TURN + 100]);
        let mut tab = tab(TURN);
        assert_eq!(tab.session_file(dir.path(), TURN + LATER), None);
        // The next turn decides.
        tab.report(CodexReport::Done, next - 1);
        tab.report(CodexReport::Working, next);
        assert_eq!(
            tab.session_file(dir.path(), next + LATER),
            Some(a.as_path())
        );
    }

    #[test]
    fn a_turn_that_is_not_in_the_old_file_drops_it() {
        let dir = tempfile::tempdir().unwrap();
        let (second, third) = (TURN + 60_000, TURN + 120_000);
        let a = session(dir.path(), "a", "codex-tui", "null", &[TURN, second]);
        let b = session(dir.path(), "b", "codex-tui", "null", &[second, third]);
        session(dir.path(), "c", "codex-tui", "null", &[third]);
        let start = || {
            let mut tab = tab(TURN);
            assert_eq!(
                tab.session_file(dir.path(), TURN + LATER),
                Some(a.as_path())
            );
            tab.report(CodexReport::Done, TURN + 5000);
            tab
        };

        // Two files fit and the known one is one of them: it stays.
        let mut tab = start();
        tab.report(CodexReport::Working, second);
        let found = tab.session_file(dir.path(), second + LATER);
        assert_eq!(found, Some(a.as_path()));

        // Two files fit, the known one doesn't.
        tab.report(CodexReport::Done, third - 1);
        tab.report(CodexReport::Working, third);
        assert_eq!(tab.session_file(dir.path(), third + LATER), None);
        assert!(b.exists());

        // No file fits: it can be late, so wait before dropping the known one.
        let mut tab = start();
        let lost = TURN + 200_000;
        tab.report(CodexReport::Working, lost);
        let found = tab.session_file(dir.path(), lost + LATER);
        assert_eq!(found, Some(a.as_path()));
        let found = tab.session_file(dir.path(), lost + CODEX_TURN_GIVE_UP_MS + 1);
        assert_eq!(found, None);
    }

    #[test]
    fn exec_subagents_and_other_times_do_not_count() {
        let dir = tempfile::tempdir().unwrap();
        session(dir.path(), "exec", "codex_exec", "\"user\"", &[TURN]);
        session(dir.path(), "sub", "codex-tui", "\"subagent\"", &[TURN]);
        session(dir.path(), "old", "codex-tui", "\"user\"", &[TURN - 60_000]);
        let mut tab = tab(TURN);
        assert_eq!(tab.session_file(dir.path(), TURN + LATER), None);
        assert!(
            tab.turn_at_ms.is_some(),
            "looks again: the file can be late"
        );
        assert_eq!(
            tab.session_file(dir.path(), TURN + CODEX_TURN_GIVE_UP_MS + 1),
            None
        );
        assert!(tab.turn_at_ms.is_none());
    }

    #[test]
    fn a_permission_keeps_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let a = session(dir.path(), "a", "codex-tui", "\"user\"", &[TURN]);
        let mut tab = tab(TURN);
        tab.title("⠙ work");
        tab.session_file(dir.path(), TURN + LATER).unwrap();
        tab.title("[ ! ] Action Required | work");
        tab.report(CodexReport::Blocked, TURN + 3000);
        tab.report(CodexReport::Working, TURN + 9000);
        assert!(tab.turn_at_ms.is_none(), "the same turn goes on");
        tab.report(CodexReport::Done, TURN + 10_000);
        tab.title("work");
        let found = tab.session_file(dir.path(), TURN + 20_000);
        assert_eq!(found, Some(a.as_path()));
    }

    /// Reports and titles as recorded from codex 0.173.
    #[test]
    fn typing_keeps_the_session_and_new_and_resume_drop_it() {
        let dir = tempfile::tempdir().unwrap();
        let again = TURN + 32_000;
        let one = session(dir.path(), "one", "codex-tui", "\"user\"", &[TURN, again]);
        let mut tab = CodexTab::default();
        tab.title("work");
        tab.report(CodexReport::Idle, TURN - 6000);
        tab.title("⠋ work");
        tab.report(CodexReport::Working, TURN - 5800);
        tab.title("work");
        tab.report(CodexReport::Idle, TURN - 5790);
        assert!(tab.turn_at_ms.is_none(), "codex starts: not a turn");

        tab.report(CodexReport::Working, TURN);
        tab.title("⠹ work");
        tab.title("⠹ one | work");
        tab.title("one | work");
        tab.report(CodexReport::Done, TURN + 170);
        // The user types the next message before the file was looked for.
        tab.report(CodexReport::Idle, TURN + 1000);
        let found = tab.session_file(dir.path(), TURN + LATER);
        assert_eq!(found, Some(one.as_path()));
        tab.report(CodexReport::Idle, TURN + 5000);
        tab.title("one | work");
        let found = tab.session_file(dir.path(), TURN + 6000);
        assert_eq!(found, Some(one.as_path()));

        // `/new`: no report at all, only the title.
        tab.title("work");
        assert_eq!(tab.session_file(dir.path(), TURN + 14_000), None);
        // `/resume`, then a message.
        tab.title("one | work");
        assert_eq!(tab.session_file(dir.path(), TURN + 25_000), None);
        tab.report(CodexReport::Working, again);
        let found = tab.session_file(dir.path(), again + LATER);
        assert_eq!(found, Some(one.as_path()));

        // From one named session to another.
        tab.report(CodexReport::Done, again + 3000);
        tab.title("other | work");
        assert_eq!(tab.session_file(dir.path(), again + 4000), None);
    }
}
