//! Which variables of the app's own environment must not reach a session.
//!
//! They describe the terminal or tool the *app* was started from (another
//! terminal, tmux, or a Claude Code session), not our terminal. Example: inside
//! a leaked Claude Code session marker, `claude` turns off transcript saving
//! ("inherited CLAUDE_CODE_CHILD_SESSION marker") or refuses to start
//! (`CLAUDECODE`). User settings for these tools in `~/.profile` / `~/.bashrc`
//! still work: the login shell sets them again.

use std::ffi::{OsStr, OsString};

/// Exact names removed.
pub const REMOVED_ENV_VARS: &[&str] = &[
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "VTE_VERSION",
    "TMUX",
    "TMUX_PANE",
    "COLUMNS",
    "LINES",
    "CLAUDECODE",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
    // The old name of `SESSION_ID_ENV` (13.2): a stale id from an old terminal.
    core_common::limits::OLD_SESSION_ID_ENV,
];

/// Set in every program a Claude Code session starts: the app was started from
/// inside one, so its `CLAUDE_CODE_*` variables are that session's markers.
pub const CLAUDE_SESSION_MARKER: &str = "CLAUDECODE";

/// Inside a Claude Code session (see [`CLAUDE_SESSION_MARKER`]) every name starting
/// with one of these is removed. Claude Code adds new session markers over time
/// (`CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_CHILD_SESSION`,
/// `CLAUDE_CODE_MESSAGING_TOKEN`…), so a prefix keeps working where a fixed list
/// would break. Outside one they are the user's own settings
/// (`CLAUDE_CODE_USE_BEDROCK` in `/etc/environment`) and stay.
pub const REMOVED_ENV_PREFIXES: &[&str] = &["CLAUDE_CODE_"];

/// `true` if `name` must not be passed on to a session. `inside_claude`: the app's
/// environment has [`CLAUDE_SESSION_MARKER`].
#[must_use]
pub fn is_removed(name: &OsStr, inside_claude: bool) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    REMOVED_ENV_VARS.contains(&name)
        || (inside_claude
            && REMOVED_ENV_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix)))
}

/// The names among `names` that must be removed (pass the app's environment).
pub fn names_to_remove(names: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let names: Vec<OsString> = names.into_iter().collect();
    let inside_claude = names.iter().any(|name| name == CLAUDE_SESSION_MARKER);
    names
        .into_iter()
        .filter(|name| is_removed(name, inside_claude))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_exact_names_and_claude_session_markers() {
        for name in [
            "TERM_PROGRAM",
            "CLAUDECODE",
            "CLAUDE_PID",
            "CLAUDE_CODE_CHILD_SESSION",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_CODE_MESSAGING_TOKEN",
        ] {
            assert!(
                is_removed(OsStr::new(name), true),
                "{name} should be removed"
            );
        }
    }

    #[test]
    fn keeps_everything_else() {
        for name in [
            "PATH",
            "HOME",
            "LANG",
            "TERM",
            "CLAUDE",
            "ANTHROPIC_API_KEY",
            "MY_CLAUDE_CODE_X",
        ] {
            assert!(!is_removed(OsStr::new(name), true), "{name} should be kept");
        }
    }

    #[test]
    fn picks_names_to_remove_from_an_environment() {
        let names = [
            "PATH",
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "VTE_VERSION",
        ];
        assert_eq!(
            names_to_remove(names.map(OsString::from)),
            ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "VTE_VERSION"].map(OsString::from)
        );
    }

    /// Started from the desktop: `CLAUDE_CODE_*` are the user's settings.
    #[test]
    fn keeps_claude_code_settings_outside_a_claude_session() {
        let names = ["PATH", "CLAUDE_CODE_USE_BEDROCK", "VTE_VERSION"];
        assert_eq!(
            names_to_remove(names.map(OsString::from)),
            [OsString::from("VTE_VERSION")]
        );
    }
}
