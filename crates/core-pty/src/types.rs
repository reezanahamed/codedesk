//! Plain data types for terminal sessions.

use std::path::PathBuf;

use core_common::limits::PTY_MAX_DIMENSION;
use serde::{Deserialize, Serialize};

use crate::error::PtyError;

/// Terminal size in character cells. Always `1..=PTY_MAX_DIMENSION` (checked by
/// [`PtySize::new`], also when read from JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "UncheckedSize")]
pub struct PtySize {
    cols: u16,
    rows: u16,
}

/// A size as it comes in, before [`PtySize::new`] has checked it.
#[derive(Deserialize)]
struct UncheckedSize {
    cols: u16,
    rows: u16,
}

impl TryFrom<UncheckedSize> for PtySize {
    type Error = PtyError;

    fn try_from(size: UncheckedSize) -> Result<Self, Self::Error> {
        Self::new(size.cols, size.rows)
    }
}

impl PtySize {
    /// A checked size. Zero or huge values are rejected, because the UI should
    /// never send them and the kernel would accept nonsense.
    pub fn new(cols: u16, rows: u16) -> Result<Self, PtyError> {
        let valid = |value: u16| (1..=PTY_MAX_DIMENSION).contains(&value);
        if valid(cols) && valid(rows) {
            Ok(Self { cols, rows })
        } else {
            Err(PtyError::InvalidSize { cols, rows })
        }
    }

    /// Columns.
    #[must_use]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Rows.
    #[must_use]
    pub fn rows(&self) -> u16 {
        self.rows
    }
}

/// What to start in a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnOptions {
    /// Program to run. `None` = the user's login shell (`$SHELL`, else the
    /// password database), started as a login shell like most terminals do.
    pub shell: Option<String>,
    /// Arguments for `shell` (ignored when `shell` is `None`).
    pub args: Vec<String>,
    /// Start folder. `None`, or a folder that doesn't exist, = the home folder.
    pub cwd: Option<PathBuf>,
    /// Extra environment variables (on top of the app's own, minus
    /// the inherited terminal variables in [`crate::env`]).
    pub env: Vec<(String, String)>,
    /// First size of the terminal.
    pub size: PtySize,
}

impl SpawnOptions {
    /// The user's shell in `cwd` with `size` and no extras.
    #[must_use]
    pub fn shell_in(cwd: Option<PathBuf>, size: PtySize) -> Self {
        Self {
            shell: None,
            args: Vec::new(),
            cwd,
            env: Vec::new(),
            size,
        }
    }

    /// Start `path` as a login shell instead of the user's own (Settings →
    /// Shell → Default shell), so `~/.profile` is read as with the default.
    /// Empty or a path that isn't a file: nothing changes (`false`).
    pub fn use_shell(&mut self, path: &str) -> bool {
        if path.is_empty() || !std::path::Path::new(path).is_file() {
            return false;
        }
        self.shell = Some(path.to_owned());
        self.args = LOGIN_SHELL_ARGS.iter().map(|&arg| arg.to_owned()).collect();
        true
    }
}

/// Makes a chosen shell a login shell. bash, zsh, fish, dash, ksh and nushell
/// all take `-l`.
pub const LOGIN_SHELL_ARGS: &[&str] = &["-l"];

/// How a session's program ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitInfo {
    /// Exit code (0 = success). When killed by a signal this is not meaningful.
    pub code: u32,
    /// Signal name if the program was killed by one (e.g. `"Hangup"`).
    pub signal: Option<String>,
    /// The connection to the server broke: how the program ended is not known.
    pub lost: bool,
    /// Another app shows this terminal now; its program runs on.
    pub moved: bool,
}

/// Bytes from a "binary string" (each char is one byte, `0..=255`), the format
/// xterm.js uses for raw input like old-style mouse reports. Chars above 255
/// can't come from the renderer; they become `?` instead of being mangled.
#[must_use]
pub fn binary_string_to_bytes(data: &str) -> Vec<u8> {
    data.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_from_json_is_checked_too() {
        let read = |json: &str| serde_json::from_str::<PtySize>(json);
        assert_eq!(
            read(r#"{"cols":80,"rows":24}"#).unwrap(),
            PtySize::new(80, 24).unwrap()
        );
        assert!(read(r#"{"cols":0,"rows":24}"#).is_err());
        assert!(read(r#"{"cols":80,"rows":65535}"#).is_err());
    }

    #[test]
    fn a_chosen_shell_starts_as_a_login_shell_if_it_exists() {
        let size = PtySize::new(80, 24).unwrap();
        let mut options = SpawnOptions::shell_in(None, size);
        assert!(!options.use_shell(""));
        assert!(!options.use_shell("/no/such/shell"));
        assert!(!options.use_shell("/"));
        assert_eq!(options.shell, None);
        assert!(options.use_shell("/bin/sh"));
        assert_eq!(options.shell.as_deref(), Some("/bin/sh"));
        assert_eq!(options.args, ["-l"]);
    }

    #[test]
    fn binary_string_maps_chars_to_single_bytes() {
        assert_eq!(
            binary_string_to_bytes("\u{1b}[M \u{ff}"),
            vec![0x1b, b'[', b'M', b' ', 0xff]
        );
        assert_eq!(binary_string_to_bytes("\u{100}"), vec![b'?']);
    }

    #[test]
    fn size_accepts_normal_values() {
        let size = PtySize::new(80, 24).unwrap();
        assert_eq!((size.cols(), size.rows()), (80, 24));
        assert!(PtySize::new(1, PTY_MAX_DIMENSION).is_ok());
    }

    #[test]
    fn size_rejects_zero_and_huge() {
        assert!(PtySize::new(0, 24).is_err());
        assert!(PtySize::new(80, 0).is_err());
        assert!(PtySize::new(PTY_MAX_DIMENSION + 1, 24).is_err());
    }

    #[test]
    fn exit_info_json_is_camel_case() {
        let info = ExitInfo {
            code: 0,
            signal: None,
            lost: false,
            moved: false,
        };
        assert_eq!(
            serde_json::to_string(&info).unwrap(),
            r#"{"code":0,"signal":null,"lost":false,"moved":false}"#
        );
    }
}
