//! Which program is in the foreground of a terminal (tab labels now, agent
//! detection in Phase 06).
//!
//! Linux: the terminal's foreground process group comes from `tcgetpgrp` on the
//! PTY (portable-pty's `process_group_leader`). Its name comes from
//! `/proc/<pid>/cmdline` (`argv[0]`), not `/proc/<pid>/comm`: some programs run
//! from a file named after their version (native `claude` is
//! `~/.local/share/claude/versions/2.1.3`), so `comm` would say `2.1.3` while
//! `argv[0]` says `claude`.

use serde::{Deserialize, Serialize};

use crate::interpreters;

/// The program in the foreground of a terminal session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundProcess {
    /// Process id of the foreground process group's leader, or of its oldest
    /// running process if the leader has ended (`echo prompt | claude`).
    /// `None` on a server: it means nothing on this computer.
    pub pid: Option<u32>,
    /// Short program name for labels, e.g. `bash`, `claude`, `vim`.
    pub name: String,
    /// `true` when the session's own shell is in the foreground (nothing else
    /// is running), so closing the tab loses nothing. `false` after `exec claude`,
    /// where the program took the shell's place.
    pub is_shell: bool,
}

/// Programs that count as "just the shell" when they took the place of the one the
/// session started with (`exec fish` in `.bashrc`).
const SHELLS: &[&str] = &[
    "ash", "bash", "csh", "dash", "elvish", "fish", "ksh", "mksh", "nu", "pwsh", "sh", "tcsh",
    "xonsh", "zsh",
];

/// Is `name` a shell, or the program the session was started with?
pub(crate) fn is_shell_name(name: &str, started_with: &str) -> bool {
    SHELLS.contains(&name) || name == base_name(started_with)
}

/// Between fork and exec a new process is still a copy of this app.
pub(crate) fn is_starting(pid: u32) -> bool {
    let program = |pid: &str| std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    program("self").is_some_and(|own| program(&pid.to_string()) == Some(own))
}

/// A display name from a process's raw `cmdline` (NUL-separated arguments),
/// falling back to `comm` when the command line is empty (kernel threads,
/// zombies) or unreadable.
#[must_use]
pub fn name_from_cmdline(cmdline: &[u8], comm: &str) -> String {
    let mut args = cmdline
        .split(|&byte| byte == 0)
        .filter(|arg| !arg.is_empty())
        .map(String::from_utf8_lossy);
    let Some(first) = args.next() else {
        return comm.trim().to_owned();
    };
    let program = base_name(&first);
    // Interpreters whose script name is more useful than their own name
    // (`node /usr/lib/node_modules/x/bin/codex.js` → `codex`).
    if interpreters::is_interpreter(&program)
        && let Some(script) = interpreters::script(&program, &args.collect::<Vec<_>>())
    {
        return strip_script_extension(&base_name(&script));
    }
    if program.is_empty() {
        comm.trim().to_owned()
    } else {
        program
    }
}

/// Last path part, without the `-` login shells put in front (`-bash` → `bash`).
fn base_name(arg: &str) -> String {
    let name = arg.rsplit('/').next().unwrap_or(arg);
    name.strip_prefix('-').unwrap_or(name).to_owned()
}

fn strip_script_extension(name: &str) -> String {
    const EXTENSIONS: &[&str] = &[".js", ".mjs", ".cjs", ".ts", ".py", ".rb", ".pl"];
    EXTENSIONS
        .iter()
        .find_map(|ext| name.strip_suffix(ext))
        .unwrap_or(name)
        .to_owned()
}

/// Read the display name of a running process from `/proc` (Linux).
/// `None` if the process is gone.
#[cfg(target_os = "linux")]
#[must_use]
pub fn process_name(pid: u32) -> Option<String> {
    let dir = std::path::PathBuf::from(format!("/proc/{pid}"));
    let comm = std::fs::read_to_string(dir.join("comm")).ok()?;
    let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
    Some(name_from_cmdline(&cmdline, &comm))
}

/// Other systems: not supported yet (v2).
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn process_name(_pid: u32) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmdline(args: &[&str]) -> Vec<u8> {
        let mut bytes = args.join("\0").into_bytes();
        bytes.push(0);
        bytes
    }

    #[test]
    fn uses_argv0_not_the_versioned_file_name() {
        assert_eq!(
            name_from_cmdline(&cmdline(&["claude"]), "2.1.333\n"),
            "claude"
        );
        assert_eq!(
            name_from_cmdline(&cmdline(&["/usr/bin/vim", "a.txt"]), "vim"),
            "vim"
        );
    }

    #[test]
    fn strips_the_login_shell_dash() {
        assert_eq!(name_from_cmdline(&cmdline(&["-bash"]), "bash"), "bash");
    }

    #[test]
    fn interpreters_show_their_script() {
        let node = cmdline(&["node", "--no-warnings", "/opt/x/bin/codex.js", "--help"]);
        assert_eq!(name_from_cmdline(&node, "node"), "codex");
        let python = cmdline(&["/usr/bin/python3.12", "-u", "/home/a/aider"]);
        assert_eq!(name_from_cmdline(&python, "python3"), "aider");
        // No script (a REPL): keep the interpreter's name.
        assert_eq!(name_from_cmdline(&cmdline(&["node"]), "node"), "node");
        // The review's cases: options with values, subcommands, code.
        let deno = cmdline(&["deno", "run", "app.ts"]);
        assert_eq!(name_from_cmdline(&deno, "deno"), "app");
        let hook = cmdline(&["node", "-r", "./hook.js", "codex"]);
        assert_eq!(name_from_cmdline(&hook, "node"), "codex");
        let warn = cmdline(&["python3", "-W", "ignore", "app.py"]);
        assert_eq!(name_from_cmdline(&warn, "python3"), "app");
        let code = cmdline(&["python3", "-c", "print(1)"]);
        assert_eq!(name_from_cmdline(&code, "python3"), "python3");
    }

    #[test]
    fn shells_and_the_started_program_count_as_the_shell() {
        assert!(is_shell_name("fish", "/bin/bash"));
        assert!(is_shell_name("my-shell", "/opt/my-shell"));
        assert!(!is_shell_name("claude", "/bin/bash"));
    }

    #[test]
    fn falls_back_to_comm_without_a_command_line() {
        assert_eq!(name_from_cmdline(b"", "kworker\n"), "kworker");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_this_process_from_proc() {
        let name = process_name(std::process::id()).unwrap();
        assert!(!name.is_empty());
        assert!(process_name(u32::MAX).is_none());
    }
}
