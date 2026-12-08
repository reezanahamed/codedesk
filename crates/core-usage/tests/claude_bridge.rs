//! Connect → run the real helper script → disconnect, in a temp home folder.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use core_common::SessionId;
use core_common::limits::{OLD_SESSION_ID_ENV, SESSION_ID_ENV};
use core_usage::claude_session::ClaudeSessions;
use core_usage::{
    AgentUsage, ClaudeBridge, CodexUsage, SessionInfoService, Terminal, UsageError, UsageService,
};
use tempfile::TempDir;

const SESSION: &str = "0c09a0d9-704a-4e02-b862-b9bcfaecbc81";

struct Home {
    dir: TempDir,
}

impl Home {
    fn new(settings: Option<&str>) -> Self {
        let home = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        if let Some(text) = settings {
            fs::create_dir_all(home.claude_dir()).unwrap();
            fs::write(home.settings(), text).unwrap();
        }
        home
    }
    fn claude_dir(&self) -> PathBuf {
        self.dir.path().join(".claude")
    }
    fn settings(&self) -> PathBuf {
        self.claude_dir().join("settings.json")
    }
    fn data(&self) -> PathBuf {
        // Needs quoting in a shell command.
        self.dir.path().join("my data's")
    }
    fn config(&self) -> PathBuf {
        self.dir.path().join("config")
    }
    fn bridge(&self) -> ClaudeBridge {
        ClaudeBridge::new(&self.claude_dir(), &self.data(), &self.config())
    }
    fn text(&self) -> String {
        fs::read_to_string(self.settings()).unwrap()
    }
    /// Runs the status line the way Claude Code does.
    fn status_line(&self, input: &str) -> Output {
        let settings: serde_json::Value = serde_json::from_str(&self.text()).unwrap();
        let command = settings["statusLine"]["command"].as_str().unwrap();
        run(command, self.dir.path(), input)
    }
    fn limits(&self) -> Vec<f64> {
        let usage = self.bridge().usage();
        usage.windows.iter().map(|w| w.used_percent).collect()
    }
}

fn run(command: &str, cwd: &Path, input: &str) -> Output {
    run_in_terminal(command, cwd, input, None)
}

/// `terminal`: what the app puts into its terminals' environment.
fn run_in_terminal(command: &str, cwd: &Path, input: &str, terminal: Option<&str>) -> Output {
    let vars: Vec<_> = terminal
        .map(|id| (SESSION_ID_ENV, id))
        .into_iter()
        .collect();
    run_with(command, cwd, input, &vars)
}

/// With exactly these session id variables (none from the test's own environment).
fn run_with(command: &str, cwd: &Path, input: &str, vars: &[(&str, &str)]) -> Output {
    let mut child = Command::new("/bin/sh")
        .args(["-c", command])
        .current_dir(cwd)
        .env("COLUMNS", "77")
        .env_remove(SESSION_ID_ENV)
        .env_remove(OLD_SESSION_ID_ENV)
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

/// What Claude Code 2.1.334 sends (shortened), with a nasty session name.
fn input(session: &str, api_ms: u32, rate_limits: &str) -> String {
    format!(
        r#"{{"session_id":"{session}","session_name":"a \"rate_limits\":{{\"five_hour\" é $(touch pwned) `id`","transcript_path":"/home/me/secret.jsonl","cwd":"/home/me/project","cost":{{"total_cost_usd":0,"total_duration_ms":1652,"total_api_duration_ms":{api_ms}}}{rate_limits},"thinking":{{"enabled":true}}}}"#
    )
}

fn limits(five_hour: Option<u32>, week: u32) -> String {
    let five_hour = five_hour.map_or(String::new(), |used| {
        format!(r#""five_hour":{{"used_percentage":{used},"resets_at":1796213335}},"#)
    });
    format!(
        r#","rate_limits":{{{five_hour}"seven_day":{{"used_percentage":{week},"resets_at":1796800135}}}}"#
    )
}

#[test]
fn saves_only_the_limits_and_shows_them() {
    let home = Home::new(Some("{\n  \"model\": \"opus\"\n}\n"));
    assert!(!home.bridge().usage().connected);
    home.bridge().connect().unwrap();
    assert!(home.bridge().usage().connected);
    assert!(home.limits().is_empty());

    let output = home.status_line(&input(SESSION, 900, &limits(Some(72), 31)));
    assert!(output.status.success());
    assert_eq!(
        (output.stdout.as_slice(), output.stderr.as_slice()),
        (&b""[..], &b""[..])
    );
    assert_eq!(home.limits(), [72.0, 31.0]);
    assert!(!home.dir.path().join("pwned").exists());

    let files: Vec<_> = fs::read_dir(home.data().join("claude-usage/limits"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        fs::read_to_string(&files[0]).unwrap(),
        r#"900 2 {"five_hour":{"used_percentage":72,"resets_at":1796213335},"seven_day":{"used_percentage":31,"resets_at":1796800135}}"#.to_owned() + "\n"
    );
}

#[test]
fn input_without_limits_changes_nothing() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    for text in [input(SESSION, 0, "").as_str(), "", "not json", "{}"] {
        assert!(home.status_line(text).status.success(), "{text}");
        assert!(home.limits().is_empty());
    }
    home.status_line(&input(SESSION, 5, &limits(Some(1), 2)));
    home.status_line(&input(SESSION, 9, ""));
    assert_eq!(home.limits(), [1.0, 2.0]);
    // Spread over lines, with spaces.
    let pretty = input(SESSION, 12, &limits(Some(3), 4))
        .replace(":{", ": {\n  ")
        .replace(",\"", ",\n  \"");
    home.status_line(&pretty);
    assert_eq!(home.limits(), [3.0, 4.0]);
}

#[test]
fn a_window_that_reset_and_an_idle_session_are_not_news() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    home.status_line(&input("idle", 100, &limits(Some(40), 50)));
    std::thread::sleep(std::time::Duration::from_millis(20));
    home.status_line(&input("busy", 100, &limits(Some(60), 70)));
    std::thread::sleep(std::time::Duration::from_millis(20));
    // The idle session's status line runs again (timer), then its window resets.
    home.status_line(&input("idle", 100, &limits(Some(40), 50)));
    home.status_line(&input("idle", 100, &limits(None, 50)));
    assert_eq!(home.limits(), [60.0, 70.0]);
    // A new reply there is news.
    home.status_line(&input("idle", 200, &limits(Some(2), 71)));
    assert_eq!(home.limits(), [2.0, 71.0]);
}

#[test]
fn the_users_own_status_line_keeps_working_and_comes_back_exactly() {
    let own = r#"printf '[%s] ' \"$COLUMNS\" \"$PWD\"; cat; echo oops >&2; exit 3"#;
    let text = format!(
        "{{\"statusLine\" : {{ \"type\":\"command\",\"padding\":1, \"command\": \"{own}\"}},\n\"env\":{{\"KEY\":\"secret\"}}}}"
    );
    let home = Home::new(Some(&text));
    let json = input(SESSION, 1, &limits(Some(1), 2)) + "\n\n";
    let before = home.status_line(&json);
    assert_eq!(before.status.code(), Some(3));

    home.bridge().connect().unwrap();
    assert!(home.text().contains("\"padding\":1"));
    let after = home.status_line(&json);
    assert_eq!(after, before);
    assert_eq!(home.limits(), [1.0, 2.0]);

    // Connecting twice must not make the helper its own "previous command".
    home.bridge().connect().unwrap();
    assert_eq!(home.status_line(&json), before);
    // Other settings are never copied.
    let note = fs::read_to_string(home.data().join("claude-usage/connection.json")).unwrap();
    assert!(!note.contains("secret"));

    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), text);
    assert!(!home.data().join("claude-usage").exists());
    assert!(!home.data().join("bin/codedesk-statusline").exists());
}

#[test]
fn a_command_that_ignores_its_input_works() {
    let home = Home::new(Some(
        r#"{"statusLine":{"type":"command","command":"echo hi"}}"#,
    ));
    home.bridge().connect().unwrap();
    // More than a pipe holds.
    let big = input(SESSION, 1, &limits(Some(1), 2)) + &" ".repeat(300_000);
    let output = home.status_line(&big);
    assert_eq!(output.stdout, b"hi\n");
    assert!(output.stderr.is_empty() && output.status.success());
}

#[test]
fn disconnect_keeps_other_changes() {
    // Without a settings file it is created and removed again.
    let home = Home::new(None);
    home.bridge().connect().unwrap();
    assert!(home.bridge().is_connected());
    home.bridge().disconnect().unwrap();
    assert!(!home.settings().exists());

    // Claude changed another setting meanwhile.
    let home = Home::new(Some("{\n  \"model\": \"opus\"\n}\n"));
    home.bridge().connect().unwrap();
    fs::write(home.settings(), home.text().replace("opus", "sonnet")).unwrap();
    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), "{\n  \"model\": \"sonnet\"\n}\n");

    // The user chose another status line meanwhile: it stays.
    let other = r#"{"statusLine":{"type":"command","command":"mine"}}"#;
    home.bridge().connect().unwrap();
    fs::write(home.settings(), other).unwrap();
    assert!(!home.bridge().is_connected());
    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), other);
}

#[test]
fn refuses_settings_it_does_not_understand() {
    for text in [
        "{ // comment\n}",
        r#"{"statusLine":{"type":"future"}}"#,
        r#"{"statusLine":{"type":"command","command":"/x/aterminal-statusline | tr a b"}}"#,
    ] {
        let home = Home::new(Some(text));
        assert!(home.bridge().connect().is_err());
        assert_eq!(home.text(), text);
        assert!(!home.data().exists());
    }
    let home = Home::new(Some("{,}"));
    assert!(matches!(
        home.bridge().disconnect(),
        Err(UsageError::BrokenSettings)
    ));
}

#[test]
fn refresh_updates_the_helper_only_when_connected() {
    let home = Home::new(Some("{}"));
    let script = home.data().join("bin/codedesk-statusline");
    home.bridge().refresh().unwrap();
    assert!(!script.exists());
    home.bridge().connect().unwrap();
    fs::write(&script, "old").unwrap();
    home.bridge().refresh().unwrap();
    assert!(
        fs::read_to_string(&script)
            .unwrap()
            .starts_with("#!/bin/sh")
    );
}

#[test]
fn the_service_reports_changes_once() {
    let home = Home::new(Some("{}"));
    let seen: Arc<Mutex<Vec<Vec<AgentUsage>>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let service = UsageService::new(
        home.bridge(),
        CodexUsage::new(&home.dir.path().join(".codex")),
        Box::new(move |usage| sink.lock().unwrap().push(usage.to_vec())),
    );
    service.poll();
    service.poll();
    assert_eq!(seen.lock().unwrap().len(), 1);
    service.connect_claude().unwrap();
    home.status_line(&input(SESSION, 1, &limits(Some(1), 2)));
    service.poll();
    service.poll();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(!seen[0][0].connected);
    assert_eq!((seen[1][0].agent, seen[1][0].windows.len()), ("claude", 2));
    assert_eq!(seen[1][1].agent, "codex");
}

#[test]
fn codex_usage_can_be_turned_off() {
    let home = Home::new(Some("{}"));
    let seen: Arc<Mutex<Vec<Vec<AgentUsage>>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let service = UsageService::new(
        home.bridge(),
        CodexUsage::new(&home.dir.path().join(".codex")),
        Box::new(move |usage| sink.lock().unwrap().push(usage.to_vec())),
    );
    service.set_codex_enabled(false);
    let agents: Vec<_> = service.get().iter().map(|usage| usage.agent).collect();
    assert_eq!(agents, ["claude"]);
    service.poll();
    service.set_codex_enabled(true);
    service.poll();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].len(), 2);
}

/// Adds model, effort and context to [`input`]; nasty texts everywhere.
fn session_input(session: &str, model: &str, context: &str, more: &str) -> String {
    input(session, 1, "").replacen(
        '{',
        &format!(
            r#"{{"cwd":"/x/\"model\":{{","model":{{"id":"claude-x-1","display_name":"{model}"}},"context_window":{{{context}}},{more}"#
        ),
        1,
    )
}

const CONTEXT: &str = r#""total_input_tokens":98900,"total_output_tokens":1200,"context_window_size":1000000,"current_usage":{"input_tokens":8500,"cache_read_input_tokens":2000},"used_percentage":10,"remaining_percentage":90"#;
const EFFORT: &str = r#""effort":{"level":"high"},"#;

fn status_line_in(home: &Home, terminal: &str, input: &str) -> Output {
    let settings: serde_json::Value = serde_json::from_str(&home.text()).unwrap();
    let command = settings["statusLine"]["command"].as_str().unwrap();
    run_in_terminal(command, home.dir.path(), input, Some(terminal))
}

#[test]
fn saves_model_effort_and_context_and_nothing_else() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    let id = SessionId::new().to_string();
    let dir = home.bridge().sessions_dir();
    let model = r#"O}\"p{ $(touch pwned) `id` é\\"#;
    let output = status_line_in(&home, &id, &session_input(SESSION, model, CONTEXT, EFFORT));
    assert!(output.status.success() && output.stdout.is_empty() && output.stderr.is_empty());
    assert!(!home.dir.path().join("pwned").exists());
    assert_eq!(
        fs::read_to_string(dir.join(&id)).unwrap(),
        format!(
            r#"{{"session":"{SESSION}","model":"{model}","model_id":"claude-x-1","effort":"high","used_percent":10,"used_tokens":98900,"window_tokens":1000000}}"#
        ) + "\n"
    );
    let saved = ClaudeSessions::new(dir.clone())
        .session(id.parse().unwrap())
        .unwrap();
    assert_eq!(
        saved.model.as_deref(),
        Some(r#"O}"p{ $(touch pwned) `id` é\"#)
    );

    // Before the first reply, for a model without effort, spread over lines.
    let empty = r#""total_input_tokens":0,"context_window_size":200000,"current_usage":null,"used_percentage":null"#;
    let pretty = session_input(SESSION, "Haiku", empty, "")
        .replace("\":", "\": ")
        .replace(",\"", ",\n  \"");
    status_line_in(&home, &id, &pretty);
    assert_eq!(
        fs::read_to_string(dir.join(&id)).unwrap(),
        format!(
            r#"{{"session":"{SESSION}","model":"Haiku","model_id":"claude-x-1","effort":null,"used_percent":null,"used_tokens":0,"window_tokens":200000}}"#
        ) + "\n"
    );
}

/// 13.2: the variable was renamed with the app; the old name still counts.
#[test]
fn reads_the_old_variable_name_too_and_prefers_the_new_one() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    let settings: serde_json::Value = serde_json::from_str(&home.text()).unwrap();
    let command = settings["statusLine"]["command"].as_str().unwrap();
    let text = session_input(SESSION, "Opus", CONTEXT, EFFORT);
    let dir = home.bridge().sessions_dir();
    let (old, new) = (SessionId::new().to_string(), SessionId::new().to_string());

    run_with(
        command,
        home.dir.path(),
        &text,
        &[(OLD_SESSION_ID_ENV, &old)],
    );
    assert!(dir.join(&old).exists());
    fs::remove_file(dir.join(&old)).unwrap();
    run_with(
        command,
        home.dir.path(),
        &text,
        &[(OLD_SESSION_ID_ENV, &old), (SESSION_ID_ENV, &new)],
    );
    assert!(dir.join(&new).exists() && !dir.join(&old).exists());
}

#[test]
fn saves_no_session_outside_the_app_or_for_odd_ids() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    let text = session_input(SESSION, "Opus", CONTEXT, EFFORT);
    home.status_line(&text);
    for id in ["", "../../evil", "a b", "$(id)"] {
        assert!(status_line_in(&home, id, &text).status.success());
    }
    let dir = home.bridge().sessions_dir();
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
}

#[test]
fn users_connected_before_are_asked_before_more_is_saved() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    // As v0.4.0 left it.
    let dir = home.bridge().sessions_dir();
    fs::remove_dir(&dir).unwrap();
    home.bridge().refresh().unwrap();
    let usage = home.bridge().usage();
    assert!(usage.connected && !usage.session_info);

    let id = SessionId::new().to_string();
    let text = session_input(SESSION, "Opus", CONTEXT, EFFORT);
    status_line_in(&home, &id, &text);
    assert!(!dir.exists());

    let settings = home.text();
    home.bridge().connect().unwrap();
    assert_eq!(home.text(), settings);
    assert!(home.bridge().usage().session_info);
    status_line_in(&home, &id, &text);
    assert!(dir.join(&id).exists());

    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), "{}");
    assert!(!dir.exists());
}

#[test]
fn two_claude_tabs_show_their_own_numbers() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&sent);
    let service = SessionInfoService::new(
        home.bridge().sessions_dir(),
        home.dir.path(),
        Box::new(move |infos| sink.lock().unwrap().push(infos.to_vec())),
    );
    let (a, b, shell) = (SessionId::new(), SessionId::new(), SessionId::new());
    let terminal = |session_id, agent, is_shell| Terminal {
        session_id,
        agent,
        pid: 0,
        is_shell,
    };
    let running = [
        terminal(a, Some("claude"), false),
        terminal(b, Some("claude"), false),
        terminal(shell, None, true),
    ];
    let model_of = |id| {
        let infos = service.get();
        let info = infos.iter().find(|info| info.session_id == id).cloned();
        info.and_then(|info| info.details.model)
    };

    let poll = |terminals: &[Terminal]| service.poll(&[a, b], terminals);
    poll(&running);
    assert_eq!(service.get().len(), 2);
    assert!(service.get().iter().all(|info| !info.found));

    // Both in the same folder.
    let status_line = |id: SessionId, model| {
        let text = session_input(SESSION, model, CONTEXT, EFFORT);
        status_line_in(&home, &id.to_string(), &text);
    };
    status_line(a, "Opus");
    status_line(b, "Sonnet");
    poll(&running);
    poll(&running);
    assert_eq!(model_of(a).as_deref(), Some("Opus"));
    assert_eq!(model_of(b).as_deref(), Some("Sonnet"));

    // An editor in front of claude keeps the numbers; the shell ends them.
    poll(&[terminal(a, None, false), running[1]]);
    assert_eq!(model_of(a), None);
    poll(&running);
    assert_eq!(model_of(a).as_deref(), Some("Opus"));
    poll(&[terminal(a, None, true), running[1]]);
    poll(&running);
    assert_eq!(model_of(a), None);
    assert_eq!(model_of(b).as_deref(), Some("Sonnet"));
    // Only real changes are reported.
    assert_eq!(sent.lock().unwrap().len(), 6);
}

#[test]
fn a_deleted_data_folder_is_made_again() {
    let home = Home::new(Some("{}"));
    let json = input(SESSION, 1, &limits(Some(1), 2));
    home.bridge().connect().unwrap();
    for at_app_start in [false, true] {
        fs::remove_dir_all(home.data()).unwrap();
        if at_app_start {
            home.bridge().refresh().unwrap();
        } else {
            home.bridge().connect().unwrap();
        }
        home.status_line(&json);
        assert_eq!(home.limits(), [1.0, 2.0]);
    }
    // Only Connect may allow more than the limits.
    assert!(!home.bridge().usage().session_info);
}

/// The user's own status line command survives a deleted data folder: it keeps
/// running after Connect / app start, and Disconnect puts it back.
#[test]
fn a_deleted_data_folder_keeps_the_users_own_status_line() {
    let text = r#"{"statusLine":{"type":"command","command":"printf mine"}}"#;
    let home = Home::new(Some(text));
    let json = input(SESSION, 1, &limits(Some(1), 2));
    home.bridge().connect().unwrap();
    for at_app_start in [false, true] {
        fs::remove_dir_all(home.data()).unwrap();
        if at_app_start {
            home.bridge().refresh().unwrap();
        } else {
            home.bridge().connect().unwrap();
        }
        assert_eq!(home.status_line(&json).stdout, b"mine");
    }
    fs::remove_dir_all(home.data()).unwrap();
    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), text);
    assert!(!home.config().join("claude-statusline.json").exists());
}

/// Makes `limits/` impossible to empty (not for root).
fn set_writable(home: &Home, writable: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if writable { 0o700 } else { 0o500 };
    let dir = home.data().join("claude-usage/limits");
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn disconnect_works_when_the_data_cannot_be_removed() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    home.status_line(&input(SESSION, 1, &limits(Some(1), 2)));
    set_writable(&home, false);
    let result = home.bridge().disconnect();
    if home.data().join("claude-usage/limits").exists() {
        set_writable(&home, true);
    }
    result.unwrap();
    assert_eq!(home.text(), "{}");
    assert!(!home.data().join("bin/codedesk-statusline").exists());
}

#[test]
fn disconnect_tries_again_when_a_busy_claude_is_in_the_way() {
    let home = Home::new(Some("{}"));
    home.bridge().connect().unwrap();
    home.status_line(&input(SESSION, 1, &limits(Some(1), 2)));
    set_writable(&home, false);
    std::thread::scope(|scope| {
        let disconnect = scope.spawn(|| home.bridge().disconnect());
        std::thread::sleep(std::time::Duration::from_millis(30));
        set_writable(&home, true);
        disconnect.join().unwrap().unwrap();
    });
    assert!(!home.data().join("claude-usage").exists());
}

/// The layout before 1.0 (decision #262): `<old>/bin/aterminal-statusline`, made by
/// connecting there and renaming the script (its content is the same).
fn connect_the_old_way(home: &Home, old: &Path) {
    ClaudeBridge::new(&home.claude_dir(), old, &home.config())
        .connect()
        .unwrap();
    fs::rename(
        old.join("bin/codedesk-statusline"),
        old.join("bin/aterminal-statusline"),
    )
    .unwrap();
    let text = home
        .text()
        .replace("codedesk-statusline", "aterminal-statusline");
    fs::write(home.settings(), text).unwrap();
}

#[test]
fn a_connection_from_before_1_0_moves_with_everything_it_knows() {
    let mine = r#"{"statusLine":{"type":"command","command":"echo mine"}}"#;
    let home = Home::new(Some(mine));
    let old = home.dir.path().join("old data's");
    connect_the_old_way(&home, &old);
    home.status_line(&input(SESSION, 5, &limits(Some(12), 34)));

    assert!(home.bridge().move_from_old(&old).unwrap());

    assert!(home.bridge().is_connected());
    assert!(!old.exists());
    assert_eq!(home.limits(), [12.0, 34.0]);
    assert!(home.bridge().usage().session_info);
    // The user's own status line still runs through the new helper.
    let output = home.status_line(&input(SESSION, 9, ""));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "mine");
    home.bridge().disconnect().unwrap();
    assert_eq!(home.text(), mine);
}

#[test]
fn nothing_moves_without_an_old_connection() {
    let mine = r#"{"statusLine":{"type":"command","command":"echo mine"}}"#;
    let home = Home::new(Some(mine));
    let old = home.dir.path().join("old");
    assert!(!home.bridge().move_from_old(&old).unwrap());
    assert_eq!(home.text(), mine);
    assert!(!Home::new(None).bridge().move_from_old(&old).unwrap());
    // Already moved: a second start changes nothing.
    connect_the_old_way(&home, &old);
    assert!(home.bridge().move_from_old(&old).unwrap());
    let moved = home.text();
    assert!(!home.bridge().move_from_old(&old).unwrap());
    assert_eq!(home.text(), moved);
}
