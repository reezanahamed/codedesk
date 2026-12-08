//! The full context list of a running claude (`/context`).
//!
//! Claude only gives it to the person at the terminal, so a second, hidden
//! `claude` loads a copy of the session and runs `/context` there: no tokens, and
//! nothing is saved. Checked with 2.1.334.

use std::process::Command;

use core_common::limits::{
    CONTEXT_MAX_BYTES, CONTEXT_MAX_ROWS, CONTEXT_TIMEOUT, SESSION_NAME_MAX_CHARS,
};
use core_common::run_limited;
use core_common::text::clean_line_to;
use serde::{Deserialize, Serialize};

use crate::claude_session::SavedSession;
use crate::error::UsageError;

/// `--strict-mcp-config` and this setting are for safety: a plain `claude -p`
/// starts a project's hooks and MCP servers without asking (tested). So MCP tools
/// are not in the list; Claude counts them as messages then.
const NO_HOOKS: &str = r#"{"disableAllHooks":true}"#;

/// The context of a claude session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextList {
    /// Tokens in use.
    pub used_tokens: u64,
    /// Size of the context window.
    pub window_tokens: u64,
    /// In Claude's order.
    pub rows: Vec<ContextRow>,
}

/// One part of the context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextRow {
    /// Claude's name for it, e.g. `Messages`.
    pub name: String,
    /// Its size.
    pub tokens: u64,
    /// What kind of space it is.
    pub kind: ContextKind,
}

/// What a row of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ContextKind {
    /// In use.
    Used,
    /// Kept free for `/compact`.
    Buffer,
    /// Free.
    Free,
}

/// One output line; only what is needed.
#[derive(Deserialize)]
struct Line {
    context_usage: Option<ContextUsage>,
}

#[derive(Deserialize)]
struct ContextUsage {
    total_tokens: u64,
    raw_max_tokens: u64,
    categories: Vec<Category>,
}

#[derive(Deserialize)]
struct Category {
    name: String,
    tokens: u64,
    kind: String,
}

/// Reads the list of the claude with process id `pid`.
///
/// # Errors
/// [`UsageError::Context`] for every problem, also an unknown format.
pub fn read(pid: u32, session: &SavedSession) -> Result<ContextList, UsageError> {
    let mut command = same_program(pid)
        .ok_or_else(|| UsageError::Context("the running claude can't be found".into()))?;
    command.args(arguments(session)?);
    run(&mut command, CONTEXT_TIMEOUT)
}

fn run(command: &mut Command, timeout: std::time::Duration) -> Result<ContextList, UsageError> {
    let output = run_limited(command, timeout, CONTEXT_MAX_BYTES)
        .map_err(|error| UsageError::Context(error.to_string()))?;
    if !output.success {
        // Its error text can hold paths: not for the log.
        return Err(UsageError::Context("the hidden claude failed".into()));
    }
    parse(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| UsageError::Context("the list has an unknown format".into()))
}

/// The session id and the model come from a file: they must look like what they
/// are, so they can't become another option.
fn arguments(session: &SavedSession) -> Result<Vec<String>, UsageError> {
    let plain = |text: &str, extra: &str| {
        text.starts_with(|c: char| c.is_ascii_alphanumeric())
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    if !plain(&session.session, "-") {
        return Err(UsageError::Context("the session id is not valid".into()));
    }
    let mut arguments: Vec<String> = [
        "-p",
        "/context",
        "--resume",
        &session.session,
        "--fork-session",
        "--no-session-persistence",
        "--output-format",
        "stream-json",
        "--verbose",
        "--strict-mcp-config",
        "--settings",
        NO_HOOKS,
    ]
    .map(str::to_owned)
    .to_vec();
    // The session's model can differ from the default one.
    if let Some(model) = session
        .model_id
        .as_deref()
        .filter(|id| plain(id, "-._:/@[]"))
    {
        arguments.extend(["--model".to_owned(), model.to_owned()]);
    }
    Ok(arguments)
}

/// The same program in the same folder with the same environment as process `pid`
/// — so the same version, login and settings, whatever the user's shell set up.
#[cfg(target_os = "linux")]
fn same_program(pid: u32) -> Option<Command> {
    use core_common::limits::SESSION_ID_ENV;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;

    /// npm installs: `node /usr/lib/…/claude`.
    const INTERPRETERS: [&str; 2] = ["node", "bun"];
    /// Linux adds this to the link when an update has replaced the program.
    const DELETED: &[u8] = b" (deleted)";

    let dir = PathBuf::from(format!("/proc/{pid}"));
    // The link works even when an update has removed the running version.
    let program = dir.join("exe");
    let mut command = Command::new(&program);
    let name = std::fs::read_link(&program).ok()?;
    let interpreter = name.file_name().is_some_and(|name| {
        let name = name.as_bytes();
        let name = name.strip_suffix(DELETED).unwrap_or(name);
        INTERPRETERS.iter().any(|known| name == known.as_bytes())
    });
    let environ = std::fs::read(dir.join("environ")).ok()?;
    if interpreter {
        let arguments = std::fs::read(dir.join("cmdline")).ok()?;
        let interpreter = name.canonicalize().unwrap_or_else(|_| name.clone());
        command.arg(script_path(&arguments, &environ, &interpreter)?);
    } else {
        command.arg0("claude");
    }
    command.current_dir(std::fs::read_link(dir.join("cwd")).ok()?);
    command.env_clear();
    for entry in environ.split(|b| *b == 0) {
        let Some(at) = entry.iter().position(|b| *b == b'=') else {
            continue;
        };
        command.env(
            OsStr::from_bytes(&entry[..at]),
            OsStr::from_bytes(&entry[at + 1..]),
        );
    }
    // It must not count as the claude in the terminal.
    command.env_remove(SESSION_ID_ENV);
    Some(command)
}

/// The script an interpreter runs (`node --no-warnings /usr/lib/…/cli.js`), from its
/// command line, else from `_`, which the shell sets to the program it started (a
/// program that sets its process title overwrites its command line). `interpreter`:
/// the running program, which is not a script.
#[cfg(target_os = "linux")]
fn script_path(
    cmdline: &[u8],
    environ: &[u8],
    interpreter: &std::path::Path,
) -> Option<std::path::PathBuf> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    let mut arguments = cmdline.split(|b| *b == 0).filter(|word| !word.is_empty());
    // After the interpreter's own name and options.
    let from_command_line = arguments
        .nth(1)
        .into_iter()
        .chain(arguments)
        .find(|word| !word.starts_with(b"-"))
        .map(|word| Path::new(OsStr::from_bytes(word)).to_path_buf())
        .filter(|path| path.is_absolute());
    from_command_line.or_else(|| {
        let started = environ
            .split(|b| *b == 0)
            .find_map(|entry| entry.strip_prefix(b"_="))?;
        // The npm link to the script: the interpreter runs its target.
        let script = Path::new(OsStr::from_bytes(started)).canonicalize().ok()?;
        (script.is_file() && script != interpreter).then_some(script)
    })
}

/// Other systems: v2.
#[cfg(not(target_os = "linux"))]
fn same_program(_pid: u32) -> Option<Command> {
    None
}

/// `None` = not the format we know.
fn parse(output: &str) -> Option<ContextList> {
    let usage = output
        .lines()
        .filter(|line| line.contains("\"context_usage\""))
        .find_map(|line| serde_json::from_str::<Line>(line).ok()?.context_usage)?;
    let rows = usage
        .categories
        .into_iter()
        // Deferred tools are not loaded, so they take no space.
        .filter(|category| category.kind != "deferred")
        .map(|category| {
            Some(ContextRow {
                name: clean_line_to(&category.name, SESSION_NAME_MAX_CHARS)?,
                tokens: category.tokens,
                kind: match category.kind.as_str() {
                    "used" => ContextKind::Used,
                    "buffer" => ContextKind::Buffer,
                    "free" => ContextKind::Free,
                    _ => return None,
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let fine = usage.raw_max_tokens > 0 && (1..=CONTEXT_MAX_ROWS).contains(&rows.len());
    fine.then_some(ContextList {
        used_tokens: usage.total_tokens,
        window_tokens: usage.raw_max_tokens,
        rows,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::path::Path;
    use std::time::Duration;

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_the_script_of_an_npm_claude() {
        let dir = tempfile::tempdir().unwrap();
        let cli = dir.path().join("cli.js");
        std::fs::write(&cli, "").unwrap();
        let link = dir.path().join("claude");
        std::os::unix::fs::symlink(&cli, &link).unwrap();
        let node = Path::new("/usr/bin/node");
        let cli_text = cli.to_str().unwrap();
        let cmdline = |words: &[&str]| words.join("\0").into_bytes();
        let environ = format!("HOME=/h\0_={}\0", link.display()).into_bytes();
        // Options of node before the script.
        let flags = cmdline(&["node", "--no-warnings", cli_text, "--resume"]);
        assert_eq!(script_path(&flags, b"", node).unwrap(), cli);
        // The process title has replaced the command line: `_` from the shell.
        let titled = cmdline(&["claude"]);
        assert_eq!(
            script_path(&titled, &environ, node).unwrap(),
            cli.canonicalize().unwrap()
        );
        assert_eq!(script_path(&titled, b"HOME=/h", node), None);
    }

    /// Shortened output of claude 2.1.334.
    const OUTPUT: &str = r#"{"type":"system","subtype":"init","mcp_servers":[]}
{"type":"assistant","message":{"content":[]},"context_usage":{"model":"claude-opus-5-5","total_tokens":315464,"raw_max_tokens":1000000,"percentage":32,"categories":[{"name":"System prompt","tokens":3157,"kind":"used"},{"name":"System tools (deferred)","tokens":14921,"kind":"deferred"},{"name":"Messages","tokens":299755,"kind":"used"},{"name":"Autocompact buffer","tokens":33000,"kind":"buffer"},{"name":"Free space","tokens":651536,"kind":"free"}],"memory_files":[{"path":"/home/me/CLAUDE.md","type":"Project","tokens":1333}]}}
{"type":"result","subtype":"success","result":"/context"}
"#;

    fn saved(session: &str, model_id: &str) -> SavedSession {
        serde_json::from_value(serde_json::json!({ "session": session, "model_id": model_id }))
            .unwrap()
    }

    #[test]
    fn parses_the_sample() {
        let list = parse(OUTPUT).unwrap();
        assert_eq!((list.used_tokens, list.window_tokens), (315_464, 1_000_000));
        let rows: Vec<_> = list
            .rows
            .iter()
            .map(|row| (row.name.as_str(), row.kind))
            .collect();
        assert_eq!(
            rows,
            [
                ("System prompt", ContextKind::Used),
                ("Messages", ContextKind::Used),
                ("Autocompact buffer", ContextKind::Buffer),
                ("Free space", ContextKind::Free),
            ]
        );
    }

    #[test]
    fn unknown_formats_give_nothing() {
        for output in [
            String::new(),
            "Context Usage: 32%".into(),
            OUTPUT.replace("context_usage", "usage"),
            OUTPUT.replace("\"kind\":\"buffer\"", "\"kind\":\"new\""),
            OUTPUT.replace("\"raw_max_tokens\":1000000", "\"raw_max_tokens\":0"),
            OUTPUT.replace("\"tokens\":3157", "\"tokens\":\"3k\""),
        ] {
            assert_eq!(parse(&output), None);
        }
    }

    #[test]
    fn slow_and_failing_programs_are_errors() {
        let sh = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        };
        let short = Duration::from_millis(50);
        assert!(matches!(
            run(&mut sh("sleep 5"), short),
            Err(UsageError::Context(_))
        ));
        let long = Duration::from_secs(5);
        assert!(run(&mut sh("exit 1"), long).is_err());
        assert!(run(&mut sh("echo hi"), long).is_err());
        let mut good = Command::new("printf");
        good.args(["%s", OUTPUT]);
        assert_eq!(run(&mut good, long).unwrap().rows.len(), 4);
    }

    #[test]
    fn never_starts_hooks_or_mcp_servers_and_checks_the_ids() {
        let arguments = arguments(&saved("78bb542c-d94d", "claude-opus-5-5[1m]")).unwrap();
        for needed in [
            "--strict-mcp-config",
            NO_HOOKS,
            "--no-session-persistence",
            "--fork-session",
        ] {
            assert!(arguments.iter().any(|a| a == needed), "{needed}");
        }
        assert_eq!(arguments.last().unwrap(), "claude-opus-5-5[1m]");
        assert!(super::arguments(&saved("--dangerous", "x")).is_err());
        let odd_model = super::arguments(&saved("a", "--settings")).unwrap();
        assert_eq!(odd_model.last().unwrap(), NO_HOOKS);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn starts_the_same_program_in_the_same_place() {
        let dir = tempfile::tempdir().unwrap();
        let mut running = Command::new("sleep")
            .arg("30")
            .current_dir(dir.path())
            .env("MARK", "a=b")
            .env("CODEDESK_SESSION_ID", "x")
            .spawn()
            .unwrap();
        // Until exec, the child is still a copy of this test.
        std::thread::sleep(Duration::from_millis(200));
        let command = same_program(running.id());
        running.kill().unwrap();
        running.wait().unwrap();
        let command = command.unwrap();
        assert_eq!(
            command.get_current_dir().unwrap(),
            dir.path().canonicalize().unwrap()
        );
        let env: Vec<_> = command
            .get_envs()
            .filter_map(|(k, v)| Some((k, v?)))
            .collect();
        assert!(env.contains(&("MARK".as_ref(), "a=b".as_ref())));
        assert!(env.iter().all(|(key, _)| *key != "CODEDESK_SESSION_ID"));
        assert!(same_program(u32::MAX).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_the_script_after_node_was_updated() {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let dir = tempfile::tempdir().unwrap();
        let (node, script) = (dir.path().join("node"), dir.path().join("claude"));
        // Not `fs::copy`: a test that starts a program at the same moment would hold
        // the new file open for writing, and then it can't be started.
        let copied = Command::new("cp").arg("/bin/sh").arg(&node).status();
        assert!(copied.unwrap().success());
        std::fs::write(&script, "echo ready; read x").unwrap();
        let mut running = Command::new(&node)
            .arg(&script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(running.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        std::fs::remove_file(&node).unwrap();
        let command = same_program(running.id());
        drop(running.stdin.take());
        running.wait().unwrap();
        let command = command.unwrap();
        assert_eq!(command.get_args().collect::<Vec<_>>(), [script.as_os_str()]);
    }
}
