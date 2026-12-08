//! Model, effort and context of the codex in a terminal, from its session file.
//!
//! Since 0.17x a background server shared by all terminals holds the session
//! files, so the process in the terminal doesn't say which one is its own. Three
//! ways to know it (checked with codex 0.173), the first that works:
//! - the session id in the window title (if the user has `thread-id` in
//!   `tui.terminal_title`; Codex cuts it, the start is enough),
//! - the file the process has open (`codex --no-daemon`),
//! - the time its turns start ([`crate::codex_turn`]), which needs no setting.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use core_common::limits::SESSION_CODEX_READ_MAX_BYTES;
use serde::Deserialize;
use time::{Duration, OffsetDateTime};

use crate::codex::read_end;
use crate::codex_turn::CodexTab;
use crate::session_info::{SessionDetails, clean_name};
use core_common::unix_ms;

/// Codex leaves out the tokens every session starts with: 301K of 475K is "38%
/// left" in `/status`, and 51K is "92% left".
const BASELINE_TOKENS: u64 = 12_000;

/// The start of an id must have at least its first four groups and one more
/// character: the time and a good part of the random bits.
const ID_MIN_CHARS: usize = 25;
const ID_MAX_CHARS: usize = 36;
const ID_DASHES: [usize; 4] = [8, 13, 18, 23];
/// Position of the version digit; Codex uses UUID version 7 (it has the time).
const ID_VERSION_AT: usize = 14;
const ID_TIME_CHARS: usize = 13;

/// The session id, or the start of it, in a window title.
#[must_use]
pub fn id_in_title(title: &str) -> Option<&str> {
    title
        .split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .find(|part| is_id(part))
}

fn is_id(text: &str) -> bool {
    (ID_MIN_CHARS..=ID_MAX_CHARS).contains(&text.len())
        && text.chars().enumerate().all(|(at, c)| {
            if ID_DASHES.contains(&at) {
                c == '-'
            } else if at == ID_VERSION_AT {
                c == '7'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// One line of a session file; only what is needed.
#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    info: Option<TokenInfo>,
}

#[derive(Deserialize)]
struct TokenInfo {
    last_token_usage: TokenUsage,
    model_context_window: Option<u64>,
}

#[derive(Deserialize)]
struct TokenUsage {
    total_tokens: u64,
}

/// A session file, read up to `offset`.
#[derive(Debug, Default)]
struct Known {
    offset: u64,
    details: SessionDetails,
}

/// Finds and reads Codex's session files; only new lines are read again.
#[derive(Debug)]
pub struct CodexSessions {
    dir: PathBuf,
    paths: HashMap<String, PathBuf>,
    known: HashMap<PathBuf, Known>,
}

impl CodexSessions {
    /// `codex_home`: Codex's folder (`~/.codex`).
    #[must_use]
    pub fn new(codex_home: &Path) -> Self {
        Self {
            dir: codex_home.join("sessions"),
            paths: HashMap::new(),
            known: HashMap::new(),
        }
    }

    /// Model, effort and context of the codex with process id `pid`. `id`: session id
    /// from its window title. `tab`: what it reported. `None` = its session isn't known.
    pub fn details(
        &mut self,
        id: Option<&str>,
        pid: u32,
        tab: Option<&mut CodexTab>,
    ) -> Option<SessionDetails> {
        let path = match id {
            Some(id) => match self.find(id) {
                Some(path) => path,
                // The file is only made with the first message.
                None => return Some(SessionDetails::default()),
            },
            None => open_session_file(&self.dir, pid).or_else(|| {
                let now_ms = unix_ms(SystemTime::now());
                Some(tab?.session_file(&self.dir, now_ms)?.to_path_buf())
            })?,
        };
        let known = self.known.entry(path.clone()).or_default();
        if let Err(error) = read_new_lines(&path, known) {
            tracing::debug!(%error, "couldn't read a Codex session file");
        }
        Some(known.details.clone())
    }

    fn find(&mut self, id: &str) -> Option<PathBuf> {
        if let Some(path) = self.paths.get(id) {
            return Some(path.clone());
        }
        let path = find_file(&self.dir, id)?;
        self.paths.insert(id.to_owned(), path.clone());
        Some(path)
    }
}

/// The only file whose name has this id. The id starts with the time (Unix ms),
/// which gives the folder; a day more on both sides, as folders use local time.
fn find_file(sessions: &Path, id: &str) -> Option<PathBuf> {
    let time: String = id
        .chars()
        .take(ID_TIME_CHARS)
        .filter(|c| *c != '-')
        .collect();
    let ms = i128::from(u64::from_str_radix(&time, 16).ok()?);
    let created = OffsetDateTime::from_unix_timestamp_nanos(ms * 1_000_000).ok()?;
    let marker = format!("-{id}");
    let mut found = Vec::new();
    for days in [-1, 0, 1] {
        let day = created.checked_add(Duration::days(days))?;
        let dir = sessions
            .join(format!("{:04}", day.year()))
            .join(format!("{:02}", u8::from(day.month())))
            .join(format!("{:02}", day.day()));
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if is_session_file(&path)
                && path.to_string_lossy().contains(&marker)
                && entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                found.push(path);
            }
        }
    }
    only(found)
}

fn is_session_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "jsonl")
        && path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("rollout-"))
}

fn only(mut paths: Vec<PathBuf>) -> Option<PathBuf> {
    paths.sort();
    paths.dedup();
    if paths.len() == 1 { paths.pop() } else { None }
}

/// Codex's background server holds the files of all terminals, so it says nothing
/// about one of them.
#[cfg(target_os = "linux")]
fn is_background_server(pid: &str) -> bool {
    fs::read(format!("/proc/{pid}/cmdline"))
        .is_ok_and(|arguments| arguments.split(|b| *b == 0).any(|a| a == b"app-server"))
}

/// The session file that a process (or a child: npm installs start the real
/// program) has open. With several (`/new`, subagents) it isn't clear: `None`.
#[cfg(target_os = "linux")]
fn open_session_file(sessions: &Path, pid: u32) -> Option<PathBuf> {
    let sessions = fs::canonicalize(sessions).ok()?;
    let children =
        fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap_or_default();
    let mut found = Vec::new();
    let children = children
        .split_whitespace()
        .filter(|child| !is_background_server(child))
        .map(str::to_owned);
    for pid in std::iter::once(pid.to_string()).chain(children) {
        for entry in fs::read_dir(format!("/proc/{pid}/fd"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Ok(path) = fs::read_link(entry.path())
                && path.starts_with(&sessions)
                && is_session_file(&path)
            {
                found.push(path);
            }
        }
    }
    only(found)
}

/// Other systems: v2.
#[cfg(not(target_os = "linux"))]
fn open_session_file(_sessions: &Path, _pid: u32) -> Option<PathBuf> {
    None
}

/// Reads the complete lines after `known.offset` (a new file: only its end).
fn read_new_lines(path: &Path, known: &mut Known) -> io::Result<()> {
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    if size < known.offset {
        *known = Known::default();
    }
    if size == known.offset {
        return Ok(());
    }
    let new_bytes = size - known.offset;
    let (start, bytes) = read_end(&mut file, size, new_bytes.min(SESSION_CODEX_READ_MAX_BYTES))?;
    // The last line can be half written: read it next time.
    let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
        return Ok(());
    };
    for line in String::from_utf8_lossy(&bytes[..end]).lines() {
        apply_line(line, &mut known.details);
    }
    known.offset = start + end as u64 + 1;
    Ok(())
}

/// Lines that can't be read (also the cut first one) are skipped.
fn apply_line(line: &str, details: &mut SessionDetails) {
    // Most lines are something else, some are huge: skip them without parsing.
    if !line.contains("\"turn_context\"") && !line.contains("\"token_count\"") {
        return;
    }
    let Ok(Line { kind, payload }) = serde_json::from_str(line) else {
        return;
    };
    if kind == "turn_context" {
        details.model = clean_name(payload.model);
        // Missing when the user hasn't chosen one.
        details.effort = clean_name(payload.effort);
    } else if kind == "event_msg"
        && payload.kind.as_deref() == Some("token_count")
        && let Some(info) = payload.info
    {
        let used = info.last_token_usage.total_tokens;
        details.used_tokens = Some(used);
        details.window_tokens = info.model_context_window;
        details.used_percent = info
            .model_context_window
            .and_then(|w| used_percent(used, w));
    }
}

/// The same number as `100 - "% left"` in Codex's `/status`.
#[allow(clippy::cast_precision_loss)] // Token counts are far below 2^52.
fn used_percent(used: u64, window: u64) -> Option<f64> {
    let window = window.checked_sub(BASELINE_TOKENS).filter(|w| *w > 0)?;
    let used = used.saturating_sub(BASELINE_TOKENS).min(window);
    Some(used as f64 / window as f64 * 100.0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::io::Write;

    const ID: &str = "01a235e4-c474-7d80-abc0-e6cdde27bcb2";
    const OTHER: &str = "01a235e4-c475-7d80-abc0-e6cdde27bcb3";

    /// Shortened lines of codex 0.173.
    fn turn(model: &str, effort: &str) -> String {
        format!(
            r#"{{"type":"turn_context","payload":{{"turn_id":"t","model":"{model}"{effort},"summary":"none"}}}}"#
        )
    }

    fn tokens(total: u64) -> String {
        format!(
            r#"{{"type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"total_tokens":999999}},"last_token_usage":{{"input_tokens":1,"total_tokens":{total}}},"model_context_window":475000}},"rate_limits":null}}}}"#
        )
    }

    fn session(home: &Path, id: &str, lines: &[String]) -> PathBuf {
        // The id's time is 2026-12-02 (UTC); the folder can be a day off.
        let dir = home.join("sessions/2026/12/03");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-12-03T00-01-00-{id}.jsonl"));
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        path
    }

    #[test]
    fn finds_the_id_in_real_titles() {
        // Codex cuts the id.
        let title = "⠋ work | 01a235e4-c474-7d80-abc0-e6cdd...";
        assert_eq!(id_in_title(title), Some("01a235e4-c474-7d80-abc0-e6cdd"));
        assert_eq!(id_in_title(ID), Some(ID));
        for title in [
            "work",
            "hello | work",
            "01a235e4-c474",
            "01a235e4-c474-4d80-abc0-e6cdd...",
            "../../01a235e4/c474-7d80-abc0-e6cdde27bcb2",
            "01a235e4-c474-7d80-abc0-e6cdde27bcb2ffff",
        ] {
            assert_eq!(id_in_title(title), None, "{title}");
        }
    }

    #[test]
    fn two_sessions_in_one_folder_keep_their_own_numbers() {
        let home = tempfile::tempdir().unwrap();
        session(home.path(), ID, &[turn("gpt-6.2-sol", ""), tokens(51_000)]);
        let high = r#","effort":"high""#;
        session(home.path(), OTHER, &[turn("gpt-x", high), tokens(301_000)]);
        let mut codex = CodexSessions::new(home.path());

        let first = codex.details(Some(&ID[..29]), 0, None).unwrap();
        assert_eq!(first.model.as_deref(), Some("gpt-6.2-sol"));
        assert_eq!(first.effort, None);
        assert_eq!(
            (first.used_tokens, first.window_tokens),
            (Some(51_000), Some(475_000))
        );
        // `/status` said "92% left" and "38% left" for these numbers.
        assert_eq!(first.used_percent.unwrap().round(), 8.0);

        let second = codex.details(Some(&OTHER[..29]), 0, None).unwrap();
        assert_eq!(second.effort.as_deref(), Some("high"));
        assert_eq!(second.used_percent.unwrap().round(), 62.0);
    }

    #[test]
    fn follows_the_file_and_waits_for_whole_lines() {
        let home = tempfile::tempdir().unwrap();
        let mut codex = CodexSessions::new(home.path());
        // Known from the title, but no message yet.
        assert_eq!(
            codex.details(Some(ID), 0, None),
            Some(SessionDetails::default())
        );

        let path = session(home.path(), ID, &[turn("a", ""), tokens(20_000)]);
        assert_eq!(
            codex.details(Some(ID), 0, None).unwrap().used_tokens,
            Some(20_000)
        );
        let mut file = fs::File::options().append(true).open(&path).unwrap();
        let (line, half) = (tokens(30_000), turn("b", ""));
        write!(file, "{line}\nnot json \"token_count\"\n{}", &half[..20]).unwrap();
        let details = codex.details(Some(ID), 0, None).unwrap();
        assert_eq!(
            (details.model.as_deref(), details.used_tokens),
            (Some("a"), Some(30_000))
        );
        writeln!(file, "{}", &half[20..]).unwrap();
        assert_eq!(
            codex.details(Some(ID), 0, None).unwrap().model.as_deref(),
            Some("b")
        );

        // Written again from the start.
        session(home.path(), ID, &[turn("c", "")]);
        let details = codex.details(Some(ID), 0, None).unwrap();
        assert_eq!(
            (details.model.as_deref(), details.used_tokens),
            (Some("c"), None)
        );
    }

    #[test]
    fn an_unclear_id_finds_nothing() {
        let home = tempfile::tempdir().unwrap();
        session(home.path(), ID, &[tokens(1)]);
        session(home.path(), &format!("{}3", &ID[..35]), &[tokens(2)]);
        assert_eq!(find_file(&home.path().join("sessions"), &ID[..29]), None);
        assert!(find_file(&home.path().join("sessions"), ID).is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_the_file_a_process_has_open() {
        let home = tempfile::tempdir().unwrap();
        let path = session(home.path(), ID, &[turn("open", "")]);
        let mut codex = CodexSessions::new(home.path());
        let pid = std::process::id();
        assert_eq!(codex.details(None, pid, None), None);
        let _open = fs::File::open(path).unwrap();
        assert_eq!(
            codex.details(None, pid, None).unwrap().model.as_deref(),
            Some("open")
        );
        // A second one: not clear which is the right one.
        let _other = fs::File::open(session(home.path(), OTHER, &[tokens(1)])).unwrap();
        assert_eq!(codex.details(None, pid, None), None);
    }

    /// The shell in the middle plays codex, its child has the file open.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_child_counts_unless_it_is_the_background_server() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        let home = tempfile::tempdir().unwrap();
        let path = session(home.path(), ID, &[turn("child", "")]);
        for (name, found) in [("codex", true), ("app-server", false)] {
            let mut parent = Command::new("sh")
                .args([
                    "-c",
                    r#"sh -c 'exec 3<"$1"; echo ready; read x; :' "$0" "$1"; :"#,
                    name,
                ])
                .arg(&path)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut ready = String::new();
            BufReader::new(parent.stdout.take().unwrap())
                .read_line(&mut ready)
                .unwrap();
            let details = CodexSessions::new(home.path()).details(None, parent.id(), None);
            // Closes its input: both shells end.
            drop(parent.stdin.take());
            parent.wait().unwrap();
            assert_eq!(details.is_some(), found, "{name}");
        }
    }

    #[test]
    fn percent_stays_in_range() {
        assert_eq!(used_percent(0, 475_000), Some(0.0));
        assert_eq!(used_percent(900_000, 475_000), Some(100.0));
        assert_eq!(used_percent(5, 12_000), None);
    }
}
