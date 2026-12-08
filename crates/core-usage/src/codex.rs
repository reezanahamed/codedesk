//! Codex writes its limits into its session files after every reply
//! (`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl`, `token_count` events). The
//! format isn't documented; checked with files of codex 0.163 and 0.173.

use std::cmp::Reverse;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use core_common::limits::{
    USAGE_CODEX_MAX_FILES, USAGE_CODEX_TAIL_BYTES, USAGE_CODEX_TAIL_MAX_BYTES,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::claude_limits::seconds_to_ms;
use crate::model::{AgentUsage, FIVE_HOURS_MINUTES, UsageWindow, WEEK_MINUTES};
use core_common::unix_ms;

/// Agent id.
pub const CODEX: &str = "codex";

/// The general limit. Others belong to single models.
const MAIN_LIMIT_ID: &str = "codex";
/// `sessions/` / year / month / day / file.
const DATE_DIRS: usize = 3;
const TAIL_GROWTH: u64 = 8;

/// One line of a session file; only what is needed.
#[derive(Deserialize)]
struct Line {
    timestamp: String,
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: String,
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    limit_id: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
}

#[derive(Deserialize)]
struct Window {
    used_percent: f64,
    window_minutes: Option<u32>,
    /// Unix seconds.
    resets_at: Option<f64>,
}

/// Limits and when Codex wrote them (Unix ms).
#[derive(Debug, Clone, PartialEq)]
pub struct CodexReport {
    /// Shortest window first, never empty.
    pub windows: Vec<UsageWindow>,
    /// From the event itself.
    pub at_ms: u64,
}

/// Parses one line; `None` when it holds no (general) limits.
#[must_use]
pub fn parse_line(line: &str) -> Option<CodexReport> {
    // Most lines are something else, some are huge: skip them without parsing.
    if !line.contains("\"rate_limits\"") {
        return None;
    }
    let line: Line = serde_json::from_str(line).ok()?;
    let limits = line.payload.rate_limits?;
    if line.payload.kind != "token_count" || limits.limit_id.is_some_and(|id| id != MAIN_LIMIT_ID) {
        return None;
    }
    let mut windows: Vec<UsageWindow> = [
        (limits.primary, FIVE_HOURS_MINUTES),
        (limits.secondary, WEEK_MINUTES),
    ]
    .into_iter()
    .filter_map(|(window, usual_minutes)| {
        let window = window?;
        Some(UsageWindow {
            // `primary` can also be the weekly window (plans without a 5-hour one).
            minutes: window.window_minutes.unwrap_or(usual_minutes),
            used_percent: window.used_percent,
            resets_at_ms: window.resets_at.map(seconds_to_ms),
        })
    })
    .collect();
    if windows.is_empty() {
        return None;
    }
    windows.sort_by_key(|window| window.minutes);
    let at = OffsetDateTime::parse(&line.timestamp, &Rfc3339).ok()?;
    Some(CodexReport {
        windows,
        at_ms: unix_ms(at.into()),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SessionFile {
    path: PathBuf,
    modified: SystemTime,
    size: u64,
}

/// Reads Codex's limits; remembers the last result while no file changes.
#[derive(Debug)]
pub struct CodexUsage {
    sessions: PathBuf,
    last: Mutex<Option<(SessionFile, Option<CodexReport>)>>,
}

impl CodexUsage {
    /// `codex_home`: Codex's folder (`~/.codex`).
    #[must_use]
    pub fn new(codex_home: &Path) -> Self {
        Self {
            sessions: codex_home.join("sessions"),
            last: Mutex::default(),
        }
    }

    /// The limits Codex reported last.
    #[must_use]
    pub fn usage(&self) -> AgentUsage {
        let report = self.report();
        AgentUsage {
            agent: CODEX,
            connected: true,
            session_info: true,
            updated_at_ms: report.as_ref().map(|report| report.at_ms),
            windows: report.map(|report| report.windows).unwrap_or_default(),
        }
    }

    fn report(&self) -> Option<CodexReport> {
        let mut files = Vec::new();
        collect_files(&self.sessions, DATE_DIRS, &mut files);
        files.sort_by_key(|file| Reverse(file.modified));
        let newest = files.first()?.clone();
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((file, report)) = &*last
            && *file == newest
        {
            return report.clone();
        }
        let report = newest_report(&files);
        *last = Some((newest, report.clone()));
        report
    }
}

/// The newest file isn't always the one with the newest limits: opening an old
/// session writes to its file too. `files` must be sorted, newest first.
fn newest_report(files: &[SessionFile]) -> Option<CodexReport> {
    let mut best: Option<CodexReport> = None;
    for file in files.iter().take(USAGE_CODEX_MAX_FILES) {
        if let Some(best) = &best
            && unix_ms(file.modified) <= best.at_ms
        {
            break; // Nothing in older files can be newer than this.
        }
        match last_report_in(file) {
            Ok(Some(report)) if best.as_ref().is_none_or(|b| report.at_ms > b.at_ms) => {
                best = Some(report);
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(%error, "couldn't read a Codex session file"),
        }
    }
    best
}

/// Every session file and when it was changed. `sessions`: `$CODEX_HOME/sessions`.
pub(crate) fn session_files(sessions: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut files = Vec::new();
    collect_files(sessions, DATE_DIRS, &mut files);
    files
        .into_iter()
        .map(|file| (file.path, file.modified))
        .collect()
}

fn collect_files(dir: &Path, levels: usize, files: &mut Vec<SessionFile>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if levels > 0 {
            if kind.is_dir() {
                collect_files(&entry.path(), levels - 1, files);
            }
            continue;
        }
        let path = entry.path();
        if !kind.is_file()
            || path
                .extension()
                .is_none_or(|extension| extension != "jsonl")
        {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && let Ok(modified) = meta.modified()
        {
            files.push(SessionFile {
                path,
                modified,
                size: meta.len(),
            });
        }
    }
}

/// The last `max_bytes` of a session file that has `size` bytes, and where they start.
pub(crate) fn read_end(
    file: &mut fs::File,
    size: u64,
    max_bytes: u64,
) -> io::Result<(u64, Vec<u8>)> {
    let start = size.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(size - start).read_to_end(&mut bytes)?;
    Ok((start, bytes))
}

/// Reads from the end: session files can have hundreds of MB.
fn last_report_in(file: &SessionFile) -> io::Result<Option<CodexReport>> {
    let mut handle = fs::File::open(&file.path)?;
    let mut tail = USAGE_CODEX_TAIL_BYTES;
    loop {
        let (start, bytes) = read_end(&mut handle, file.size, tail)?;
        let text = String::from_utf8_lossy(&bytes);
        // A cut first line isn't valid JSON: `parse_line` ignores it.
        if let Some(report) = text.lines().rev().find_map(parse_line) {
            return Ok(Some(report));
        }
        if start == 0 || tail >= USAGE_CODEX_TAIL_MAX_BYTES {
            return Ok(None);
        }
        tail = (tail * TAIL_GROWTH).min(USAGE_CODEX_TAIL_MAX_BYTES);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::time::Duration;

    /// A real line (codex 0.173), numbers changed.
    fn line(timestamp: &str, limits: &str) -> String {
        format!(
            r#"{{"timestamp":"{timestamp}","ordinal":16,"type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":17323}},"model_context_window":475000}},"rate_limits":{limits}}}}}"#
        )
    }

    fn both(five_hour: u32) -> String {
        format!(
            r#"{{"limit_id":"codex","limit_name":null,"primary":{{"used_percent":{five_hour}.0,"window_minutes":300,"resets_at":1796213335}},"secondary":{{"used_percent":54.0,"window_minutes":10080,"resets_at":1796800135}},"credits":{{"has_credits":false,"unlimited":false,"balance":"0"}},"plan_type":"plus","rate_limit_reached_type":null}}"#
        )
    }

    /// Writes a session file that was last changed at `changed_ms`.
    fn session(home: &Path, day: &str, name: &str, text: &str, changed_ms: u64) {
        let dir = home.join("sessions/2026/12").join(day);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-{name}.jsonl"));
        fs::write(&path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(changed_ms))
            .unwrap();
    }

    const T_0700: &str = "2026-12-02T07:00:00.000Z";
    const MS_0700: u64 = 1_796_194_800_000;
    const HOUR_MS: u64 = 3_600_000;

    #[test]
    fn parses_both_windows() {
        let report = parse_line(&line(T_0700, &both(22))).unwrap();
        assert_eq!(report.at_ms, MS_0700);
        assert_eq!(
            report.windows[0],
            UsageWindow {
                minutes: 300,
                used_percent: 22.0,
                resets_at_ms: Some(1_796_213_335_000)
            }
        );
        assert_eq!(report.windows[1].minutes, 10080);
    }

    #[test]
    fn parses_weekly_only_and_skips_other_limits() {
        let weekly = r#"{"limit_id":null,"primary":{"used_percent":7.5,"window_minutes":10080,"resets_at":null},"secondary":null}"#;
        let report = parse_line(&line(T_0700, weekly)).unwrap();
        assert_eq!(report.windows.len(), 1);
        assert_eq!(report.windows[0].minutes, 10080);

        let model = both(90).replace("\"limit_id\":\"codex\"", "\"limit_id\":\"codex_other\"");
        for limits in [
            model.as_str(),
            "null",
            r#"{"primary":null,"secondary":null}"#,
        ] {
            assert_eq!(parse_line(&line(T_0700, limits)), None, "{limits}");
        }
        // A chat about rate limits isn't a report.
        assert_eq!(
            parse_line(
                r#"{"timestamp":"x","payload":{"type":"message","text":"\"rate_limits\""}}"#
            ),
            None
        );
    }

    #[test]
    fn finds_the_last_report_in_a_big_file() {
        let home = tempfile::tempdir().unwrap();
        let huge = format!("{{\"payload\":\"{}\"}}\n", "é".repeat(400_000));
        let text = format!(
            "{}\n{}\n{huge}",
            line(T_0700, &both(1)),
            line("2026-12-02T07:30:00Z", &both(2)),
        );
        session(home.path(), "02", "a", &text, MS_0700 + HOUR_MS);
        let usage = CodexUsage::new(home.path()).usage();
        assert_eq!(usage.windows[0].used_percent, 2.0);
        assert_eq!(usage.updated_at_ms, Some(MS_0700 + HOUR_MS / 2));
    }

    #[test]
    fn an_old_session_that_was_only_opened_does_not_win() {
        let home = tempfile::tempdir().unwrap();
        let old = line("2026-12-01T07:00:00Z", &both(80));
        session(home.path(), "01", "old", &old, MS_0700 + HOUR_MS);
        session(home.path(), "02", "new", &line(T_0700, &both(5)), MS_0700);
        session(home.path(), "02", "empty", "{}\n", MS_0700 + 2 * HOUR_MS);
        let usage = CodexUsage::new(home.path()).usage();
        assert_eq!(usage.windows[0].used_percent, 5.0);
        assert_eq!(usage.updated_at_ms, Some(MS_0700));
    }

    #[test]
    fn sees_new_replies_and_works_without_codex() {
        let home = tempfile::tempdir().unwrap();
        let codex = CodexUsage::new(home.path());
        assert_eq!(codex.usage().windows, vec![]);
        session(home.path(), "02", "a", &line(T_0700, &both(5)), MS_0700);
        assert_eq!(codex.usage().windows[0].used_percent, 5.0);
        let more = line("2026-12-02T08:00:00Z", &both(6));
        session(home.path(), "02", "a", &more, MS_0700 + HOUR_MS);
        assert_eq!(codex.usage().windows[0].used_percent, 6.0);
    }
}
