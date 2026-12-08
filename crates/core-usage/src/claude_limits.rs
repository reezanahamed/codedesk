//! Reads the limits saved by `statusline.sh` (one file per Claude session).

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use core_common::limits::{USAGE_CLAUDE_KEEP, USAGE_CLAUDE_MAX_BYTES};
use serde::Deserialize;

use crate::model::{FIVE_HOURS_MINUTES, UsageWindow, WEEK_MINUTES};
use core_common::unix_ms;

/// `rate_limits` in Claude Code's status line JSON. Every window can be missing.
#[derive(Debug, Deserialize)]
struct RateLimits {
    five_hour: Option<Window>,
    seven_day: Option<Window>,
}

#[derive(Debug, Deserialize)]
struct Window {
    used_percentage: Option<f64>,
    /// Unix seconds.
    resets_at: Option<f64>,
}

/// Parses `rate_limits` into windows, shortest first.
#[must_use]
pub fn parse_rate_limits(json: &str) -> Vec<UsageWindow> {
    let Ok(limits) = serde_json::from_str::<RateLimits>(json) else {
        return Vec::new();
    };
    [
        (FIVE_HOURS_MINUTES, limits.five_hour),
        (WEEK_MINUTES, limits.seven_day),
    ]
    .into_iter()
    .filter_map(|(minutes, window)| {
        let window = window?;
        Some(UsageWindow {
            minutes,
            used_percent: window.used_percentage?,
            resets_at_ms: window.resets_at.map(seconds_to_ms),
        })
    })
    .collect()
}

/// Unix seconds from JSON → ms. Negative or absurd numbers are cut to the range of `u64`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn seconds_to_ms(seconds: f64) -> u64 {
    (seconds * 1000.0) as u64
}

/// The newest limits of all sessions, and when they were saved. Each window comes
/// from the newest session that has it (Claude leaves out a window that has reset).
#[must_use]
pub fn read_newest(limits_dir: &Path) -> (Vec<UsageWindow>, Option<u64>) {
    let mut files = limit_files(limits_dir);
    files.sort_by_key(|(_, modified)| Reverse(*modified));
    let mut windows: Vec<UsageWindow> = Vec::new();
    let mut updated = None;
    for (path, modified) in files {
        let Some(found) = read_file(&path) else {
            continue;
        };
        for window in found {
            updated = updated.or(Some(unix_ms(modified)));
            if windows.iter().all(|known| known.minutes != window.minutes) {
                windows.push(window);
            }
        }
        if windows.len() == 2 {
            break;
        }
    }
    windows.sort_by_key(|window| window.minutes);
    (windows, updated)
}

/// Deletes saved limits that are too old to say anything.
pub fn remove_old(limits_dir: &Path, now: SystemTime) {
    for (path, modified) in limit_files(limits_dir) {
        if now
            .duration_since(modified)
            .is_ok_and(|age| age > USAGE_CLAUDE_KEEP)
        {
            let _ = fs::remove_file(path);
        }
    }
}

fn limit_files(limits_dir: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = fs::read_dir(limits_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            (meta.is_file() && meta.len() <= USAGE_CLAUDE_MAX_BYTES)
                .then(|| Some((entry.path(), meta.modified().ok()?)))?
        })
        .collect()
}

/// `<reply time> <number of windows> <rate_limits JSON>`
fn read_file(path: &Path) -> Option<Vec<UsageWindow>> {
    if path.extension().is_some() {
        return None; // A `.tmp` file that is being written.
    }
    let text = fs::read_to_string(path).ok()?;
    Some(parse_rate_limits(text.splitn(3, ' ').nth(2)?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::time::Duration;

    const BOTH: &str = r#"{"five_hour":{"used_percentage":23.5,"resets_at":1738425600},"seven_day":{"used_percentage":41,"resets_at":1738857600}}"#;

    fn save(dir: &Path, name: &str, json: &str, age_secs: u64) {
        let path = dir.join(name);
        fs::write(&path, format!("12 2 {json}\n")).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(age_secs))
            .unwrap();
    }

    #[test]
    fn parses_the_documented_sample() {
        assert_eq!(
            parse_rate_limits(BOTH),
            vec![
                UsageWindow {
                    minutes: 300,
                    used_percent: 23.5,
                    resets_at_ms: Some(1_738_425_600_000)
                },
                UsageWindow {
                    minutes: 10080,
                    used_percent: 41.0,
                    resets_at_ms: Some(1_738_857_600_000)
                },
            ]
        );
    }

    #[test]
    fn missing_windows_and_other_limits_are_fine() {
        let weekly = r#"{"seven_day":{"used_percentage":5,"resets_at":null},"spend_limit":{"used_percentage":120,"period":"monthly"}}"#;
        let windows = parse_rate_limits(weekly);
        assert_eq!(windows.len(), 1);
        assert_eq!((windows[0].minutes, windows[0].resets_at_ms), (10080, None));
        assert!(parse_rate_limits("{}").is_empty());
        assert!(parse_rate_limits("not json").is_empty());
    }

    #[test]
    fn the_newest_session_wins_per_window() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "old", BOTH, 600);
        save(
            dir.path(),
            "new",
            r#"{"seven_day":{"used_percentage":60,"resets_at":1}}"#,
            60,
        );
        fs::write(dir.path().join("new.7.tmp"), "half").unwrap();
        fs::write(dir.path().join("broken"), "x").unwrap();
        let (windows, updated) = read_newest(dir.path());
        assert_eq!(windows[0].used_percent, 23.5);
        assert_eq!(windows[1].used_percent, 60.0);
        let age = unix_ms(SystemTime::now()) - updated.unwrap();
        assert!((60_000..120_000).contains(&age), "{age}");
    }

    #[test]
    fn old_files_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "old", BOTH, 9 * 24 * 60 * 60);
        save(dir.path(), "new", BOTH, 60);
        remove_old(dir.path(), SystemTime::now());
        assert_eq!(limit_files(dir.path()).len(), 1);
        assert_eq!(read_newest(Path::new("/nope")), (vec![], None));
    }
}
