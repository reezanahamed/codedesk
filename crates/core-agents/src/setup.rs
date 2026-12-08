//! The visible install / update script (workflow 12), and how the user's shell
//! runs it and the check of [`crate::installed`].
//!
//! Both run through the user's own shell (login + interactive), because only
//! that has the `PATH` the user's terminals have (`~/.profile`, nvm in
//! `~/.bashrc`…). The script itself runs in `sh` and is passed in an environment
//! variable, so it needs no quoting for bash, zsh or fish.

use serde::Deserialize;

use crate::error::AgentError;
use crate::registry::{self, SETUP_APP};

/// Holds the script for the inner `sh`.
pub const SCRIPT_VAR: &str = "ATERMINAL_SETUP_SCRIPT";

/// What to do with an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetupAction {
    /// Install it.
    Install,
    /// Update it.
    Update,
}

/// The command a shell gets: run the script in [`SCRIPT_VAR`] with `sh`.
fn run_script() -> String {
    format!("exec sh -c \"${SCRIPT_VAR}\"")
}

/// Arguments that make a shell run the script in [`SCRIPT_VAR`].
#[must_use]
pub fn shell_args() -> Vec<String> {
    vec!["-lic".to_owned(), run_script()]
}

/// Program and arguments that run the script in [`SCRIPT_VAR`] on a server, through
/// the login shell there.
#[must_use]
pub fn remote_shell() -> (String, Vec<String>) {
    let start = r#"exec "${SHELL:-/bin/sh}" -lic "$0""#.to_owned();
    ("sh".to_owned(), vec!["-c".to_owned(), start, run_script()])
}

/// The user's shell.
#[must_use]
pub fn user_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

/// The script of an `install · <agent>` tab: shows and runs the official command,
/// says how it went, then becomes a fresh login shell (with the new `PATH`).
/// It reports its state like an agent does, so the tab dot and the list follow.
///
/// # Errors
/// [`AgentError::UnknownAgent`].
pub fn setup_script(agent: &str, action: SetupAction) -> Result<String, AgentError> {
    let (agent, setup) = registry::installable()
        .find(|(known, _)| known.id == agent)
        .ok_or_else(|| AgentError::UnknownAgent(agent.to_owned()))?;
    let (doing, done, command) = match action {
        SetupAction::Install => ("Installing", "installed", setup.install),
        SetupAction::Update => ("Updating", "up to date", setup.update),
    };
    let id = agent.id;
    let report =
        |state: &str| format!("printf '\\033]7501;state={state}:app={SETUP_APP}\\033\\\\'");
    let (working, finished, failed) = (report("working"), report("done"), report("error"));
    Ok(format!(
        r#"unset {SCRIPT_VAR}
shell="${{SHELL:-/bin/sh}}"
{working}
printf '\033[90m%s\033[0m\n\n\033[90m$ %s\033[0m\n' '{doing} {id} with its official command…' '{command}'
# Ctrl+C stops the command, not this script.
trap : INT
sh -c '{command}'
code=$?
# A new login shell has the PATH your next tabs will have.
if [ "$code" -eq 0 ] && "$shell" -lic 'command -v {id}' >/dev/null 2>&1 </dev/null; then
  printf '\n\033[32m✓ {id} {done}. Type {id} to start.\033[0m\n\n'
  {finished}
else
  printf '\n\033[31m✗ That did not work. Read the messages above.\033[0m\n\n'
  {failed}
fi
trap - INT
exec "$shell" -l
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_scripts_are_visible_and_need_a_known_agent() {
        let script = setup_script("codex", SetupAction::Install).unwrap();
        assert_eq!(
            script
                .matches("https://chatgpt.com/codex/install.sh")
                .count(),
            2,
            "shown and run"
        );
        assert!(
            setup_script("claude", SetupAction::Update)
                .unwrap()
                .contains("sh -c 'claude update'")
        );
        for agent in ["aider", "rm -rf", ""] {
            assert!(setup_script(agent, SetupAction::Install).is_err());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn scripts_are_valid_sh() {
        let mut scripts = vec![crate::installed::check_script()];
        for (agent, _) in registry::installable() {
            for action in [SetupAction::Install, SetupAction::Update] {
                scripts.push(setup_script(agent.id, action).unwrap());
            }
        }
        for script in scripts {
            let status = std::process::Command::new("sh")
                .args(["-n", "-c", &script])
                .status();
            assert!(status.unwrap().success(), "{script}");
        }
    }
}
