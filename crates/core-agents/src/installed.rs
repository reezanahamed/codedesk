//! Which agents are installed: one run of the user's shell (see [`crate::setup`]
//! for why) checks every installable agent and what it needs.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;

use core_common::ProcessError;
use core_common::limits::{AGENT_CHECK_MAX_BYTES, AGENT_CHECK_TIMEOUT};
use core_common::text::{clean_line, clean_line_to};
use serde::Serialize;

use crate::error::AgentError;
use crate::registry::{self, Requirement};
use crate::setup::{SCRIPT_VAR, shell_args, user_shell};

/// Starts lines that are our answers, not output of the user's startup files.
const MARK: &str = "@@codedesk";

/// The word of the last answer line.
const END: &str = "end";

/// Longest version text shown.
const VERSION_MAX_CHARS: usize = 24;

/// Something to get before an agent can be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    /// Plain words, e.g. `Node.js 20 or newer`.
    pub label: &'static str,
    /// Where to get it.
    pub url: &'static str,
}

/// One row of the Agents list (ui-spec §5.16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    /// Agent id (`claude`).
    pub id: &'static str,
    /// Found on this computer.
    pub installed: bool,
    /// Its version, if it told.
    pub version: Option<String>,
    /// Must be installed first (only when the agent isn't installed).
    pub missing: Option<Missing>,
}

/// Finds every installable agent. Blocking (runs a shell, up to
/// [`AGENT_CHECK_TIMEOUT`]). `env_remove`: variables the shell must not inherit.
///
/// # Errors
/// The shell can't start, is too slow, or gives no answer.
pub fn check_installed(env_remove: &[OsString]) -> Result<Vec<AgentInfo>, AgentError> {
    // `setsid`: an interactive shell takes control of its terminal. Without a
    // session of its own it would do that to the terminal the app was started from.
    let mut command = Command::new("setsid");
    command
        .arg(user_shell())
        .args(shell_args())
        .env(SCRIPT_VAR, check_script());
    for name in env_remove {
        command.env_remove(name);
    }
    let output = run_check(command)?;
    parse_check(&output).ok_or_else(|| AgentError::NoAnswer(last_line(&output)))
}

/// Runs the check; its output and errors come through one pipe. Stops reading at
/// the end line: a program that the user's startup files start in the background
/// can keep the pipe open for a long time.
fn run_check(mut command: Command) -> Result<String, ProcessError> {
    let (reader, writer) = std::io::pipe()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn()?;
    // Only the shell may hold the write ends, or the end of the output never comes.
    drop(command);
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("agent-check".into())
        .spawn(move || {
            let _ = sender.send(read_answer(reader));
        })?;
    let answer = receiver.recv_timeout(AGENT_CHECK_TIMEOUT);
    // The answer is there (or too late): the shell has nothing left to do.
    let _ = child.kill();
    let _ = child.wait();
    Ok(answer.map_err(|_| ProcessError::Timeout)??)
}

/// Lines up to the end line, at most [`AGENT_CHECK_MAX_BYTES`].
fn read_answer(reader: impl Read) -> std::io::Result<String> {
    let mut reader = BufReader::new(reader.take(AGENT_CHECK_MAX_BYTES as u64));
    let mut answer = Vec::new();
    loop {
        let start = answer.len();
        if reader.read_until(b'\n', &mut answer)? == 0 {
            break;
        }
        if is_end(&String::from_utf8_lossy(&answer[start..])) {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

fn is_end(line: &str) -> bool {
    line.trim_end().strip_prefix(MARK).map(str::trim_start) == Some(END)
}

/// The last line that is not ours: the reason a broken check gives.
fn last_line(output: &str) -> String {
    output
        .lines()
        .rev()
        .filter(|line| !line.starts_with(MARK))
        .find_map(clean_line)
        .unwrap_or_default()
}

/// Prints `MARK found <program>` and `MARK version <program> <text>` lines, then
/// `MARK end`.
pub(crate) fn check_script() -> String {
    let mut script = format!("unset {SCRIPT_VAR}\n");
    let mut check = |program: &str| {
        script.push_str(&format!(
            "if command -v {program} >/dev/null 2>&1; then\n\
             printf '\\n{MARK} found {program}\\n'\n\
             printf '{MARK} version {program} %s\\n' \
             \"$({program} --version 2>/dev/null </dev/null | head -n 1)\"\nfi\n"
        ));
    };
    for (agent, setup) in registry::installable() {
        check(agent.id);
        check(setup.requires.program);
        if let Some((program, _)) = setup.requires.min_major {
            check(program);
        }
    }
    script.push_str(&format!("printf '{MARK} {END}\\n'\n"));
    script
}

/// The first `1.2` / `1.2.3` in a `--version` line (`codex-cli 0.171.0`).
fn version_number(line: &str) -> Option<String> {
    line.split(|c: char| c.is_whitespace() || c == ',')
        .map(|word| word.trim_start_matches('v'))
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.'))
        .and_then(|word| clean_line_to(word, VERSION_MAX_CHARS))
}

/// `None` if the script didn't run to its end.
fn parse_check(output: &str) -> Option<Vec<AgentInfo>> {
    let mut found: HashMap<&str, Option<String>> = HashMap::new();
    let mut complete = false;
    for line in output.lines() {
        let Some(answer) = line.trim_end().strip_prefix(MARK) else {
            continue;
        };
        let mut words = answer.trim_start().splitn(3, ' ');
        match (words.next(), words.next(), words.next()) {
            (Some("found"), Some(program), _) => {
                found.entry(program).or_default();
            }
            (Some("version"), Some(program), Some(text)) => {
                found.insert(program, version_number(text));
            }
            (Some(END), ..) => complete = true,
            _ => {}
        }
    }
    complete.then(|| {
        registry::installable()
            .map(|(agent, setup)| {
                let version = found.get(agent.id);
                AgentInfo {
                    id: agent.id,
                    installed: version.is_some(),
                    version: version.cloned().flatten(),
                    missing: missing(&setup.requires, &found).filter(|_| version.is_none()),
                }
            })
            .collect()
    })
}

fn missing(needed: &Requirement, found: &HashMap<&str, Option<String>>) -> Option<Missing> {
    let new_enough = needed.min_major.is_none_or(|(program, min)| {
        found
            .get(program)
            .and_then(Option::as_deref)
            .and_then(|version| version.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|major| major >= min)
    });
    (!found.contains_key(needed.program) || !new_enough).then_some(Missing {
        label: needed.label,
        url: needed.url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(lines: &[&str]) -> Vec<AgentInfo> {
        parse_check(&lines.join("\n")).unwrap()
    }

    #[test]
    fn reads_versions() {
        for (line, version) in [
            ("2.1.334 (Claude Code)", "2.1.334"),
            ("codex-cli 0.171.0", "0.171.0"),
            ("0.72.0", "0.72.0"),
            ("v24.22.1", "24.22.1"),
        ] {
            assert_eq!(version_number(line).as_deref(), Some(version));
        }
        assert_eq!(version_number("error: no version"), None);
    }

    fn agent<'a>(list: &'a [AgentInfo], id: &str) -> &'a AgentInfo {
        list.iter().find(|agent| agent.id == id).unwrap()
    }

    #[test]
    fn reads_the_check_between_other_output() {
        let list = answer(&[
            "Welcome to my shell!",
            "@@codedesk found claude\r",
            "@@codedesk version claude 2.1.334 (Claude Code)\r",
            "@@codedesk found curl",
            "@@codedesk version curl curl 8.5.0 (x86_64)",
            "@@codedesk end",
        ]);
        assert_eq!(list.len(), 4);
        assert_eq!(
            list[0],
            AgentInfo {
                id: "claude",
                installed: true,
                version: Some("2.1.334".into()),
                missing: None,
            }
        );
        assert!(!list[1].installed && list[1].missing.is_none());
        // agy needs curl, found.
        assert!(!agent(&list, "agy").installed && agent(&list, "agy").missing.is_none());
        assert_eq!(
            agent(&list, "gemini").missing.as_ref().unwrap().label,
            "Node.js 20 or newer"
        );
        assert_eq!(parse_check("@@codedesk found claude"), None, "cut off");
    }

    #[test]
    fn checks_the_node_version() {
        let with_node = |version: &str| {
            let node = format!("@@codedesk version node {version}");
            let list = answer(&["@@codedesk found npm", &node, "@@codedesk end"]);
            agent(&list, "gemini").missing.is_none()
        };
        assert!(with_node("v20.0.0"));
        assert!(with_node("v24.1.0"));
        assert!(!with_node("v18.19.1"));
        assert!(!with_node(""));
    }

    /// A program started in the background keeps the output open; the answer
    /// counts at once.
    #[cfg(unix)]
    #[test]
    fn the_answer_does_not_wait_for_background_programs() {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "sleep 10 & printf 'hello\\n@@codedesk found claude\\n@@codedesk end\\n'",
        ]);
        let start = std::time::Instant::now();
        let output = run_check(command).unwrap();
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        assert!(answer(&output.lines().collect::<Vec<_>>())[0].installed);
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_check_tells_its_last_error() {
        let mut command = Command::new("sh");
        command.args(["-c", "echo first >&2; echo '.bashrc: line 3: oops' >&2"]);
        let output = run_check(command).unwrap();
        assert_eq!(parse_check(&output), None);
        assert_eq!(last_line(&output), ".bashrc: line 3: oops");
    }
}
