//! Finds "command not found" for an agent the app can install.

use std::time::Instant;

use core_common::limits::{NOT_FOUND_MAX_BYTES, NOT_FOUND_WINDOW};

use crate::registry;

/// The command a line of shell output says is missing (bash, zsh, fish, dash,
/// Ubuntu's `command-not-found`).
fn missing_command(line: &str) -> Option<&str> {
    let line = line.trim();
    // zsh: command not found: gemini
    if let Some((_, command)) = line.split_once("command not found: ") {
        return Some(command);
    }
    // fish: Unknown command: gemini
    if let Some(command) = line.strip_prefix("fish: Unknown command: ") {
        return Some(command);
    }
    // Command 'gemini' not found, did you mean: …
    if let Some((command, rest)) = line
        .strip_prefix("Command '")
        .and_then(|rest| rest.split_once('\''))
        && rest.starts_with(" not found")
    {
        return Some(command);
    }
    // bash: gemini: command not found  ·  sh: 1: gemini: not found
    let before = line
        .strip_suffix(": command not found")
        .or_else(|| line.strip_suffix(": not found"))?;
    before.rsplit(": ").next()
}

/// Removes `ESC [ … letter` (colors).
fn without_colors(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            clean.push(c);
        } else if chars.next() == Some('[') {
            let _ = chars.find(char::is_ascii_alphabetic);
        }
    }
    clean
}

/// The installable agent a shell's output says is missing.
#[must_use]
pub fn missing_agent(output: &str) -> Option<&'static str> {
    without_colors(output).lines().find_map(|line| {
        let command = missing_command(line)?;
        registry::installable()
            .find(|(agent, _)| agent.programs.contains(&command))
            .map(|(agent, _)| agent.id)
    })
}

/// Looks at the first output after each Enter, so normal output costs nothing.
#[derive(Debug, Default)]
pub struct NotFoundScanner {
    armed_at: Option<Instant>,
    seen: Vec<u8>,
}

impl NotFoundScanner {
    /// Bytes were sent to the shell.
    pub fn input(&mut self, data: &[u8], now: Instant) {
        if data.contains(&b'\r') {
            self.armed_at = Some(now);
            self.seen.clear();
        }
    }

    /// Something else runs: its output says nothing about the shell.
    pub fn disarm(&mut self) {
        self.armed_at = None;
        self.seen = Vec::new();
    }

    /// The shell printed something. Reports a missing agent once per Enter.
    pub fn output(&mut self, data: &[u8], now: Instant) -> Option<&'static str> {
        let armed_at = self.armed_at?;
        let room = NOT_FOUND_MAX_BYTES.saturating_sub(self.seen.len());
        self.seen.extend_from_slice(&data[..data.len().min(room)]);
        let found = missing_agent(&String::from_utf8_lossy(&self.seen));
        let over = self.seen.len() >= NOT_FOUND_MAX_BYTES
            || now.saturating_duration_since(armed_at) > NOT_FOUND_WINDOW;
        if found.is_some() || over {
            self.disarm();
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn knows_the_messages_of_common_shells() {
        for line in [
            "bash: gemini: command not found",
            "-bash: gemini: command not found\r",
            "bash: line 1: gemini: command not found",
            "gemini: command not found",
            "zsh: command not found: gemini",
            "fish: Unknown command: gemini",
            "sh: 1: gemini: not found",
            "Command 'gemini' not found, did you mean:",
            "\u{1b}[31mzsh: command not found: gemini\u{1b}[0m",
        ] {
            assert_eq!(missing_agent(line), Some("gemini"), "{line:?}");
        }
        assert_eq!(missing_agent("bash: agy: command not found"), Some("agy"));
    }

    #[test]
    fn only_agents_the_app_can_install() {
        for line in [
            "bash: gemni: command not found",
            "bash: aider: command not found",
            "bash: ./gemini: No such file or directory",
            "Command 'sl' not found, but can be installed with:",
            "gemini",
            "gemini is a command not found in nature",
            "cat: gemini: No such file or directory",
        ] {
            assert_eq!(missing_agent(line), None, "{line:?}");
        }
    }

    #[test]
    fn scans_only_right_after_enter() {
        let now = Instant::now();
        let line = b"bash: codex: command not found\r\n";
        let mut scanner = NotFoundScanner::default();
        assert_eq!(scanner.output(line, now), None, "no Enter yet");
        scanner.input(b"codex", now);
        assert_eq!(scanner.output(line, now), None);
        scanner.input(b"\r", now);
        // Split over two batches, reported once.
        assert_eq!(scanner.output(&line[..12], now), None);
        assert_eq!(scanner.output(&line[12..], now), Some("codex"));
        assert_eq!(scanner.output(line, now), None);

        scanner.input(b"\r", now);
        scanner.output(b"x", now + NOT_FOUND_WINDOW + Duration::from_millis(1));
        assert_eq!(scanner.output(line, now), None, "too late");

        scanner.input(b"\r", now);
        scanner.output(&vec![b'x'; NOT_FOUND_MAX_BYTES], now);
        assert_eq!(scanner.output(line, now), None, "too much output");
    }
}
