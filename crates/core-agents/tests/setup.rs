//! Runs the real check and the real install-tab script with the user's shell
//! (Linux). The install command itself is replaced: nothing is installed.
#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use core_agents::setup::{SCRIPT_VAR, shell_args, user_shell};
use core_agents::{SetupAction, check_installed, setup_script};
use core_pty::{LocalPty, PtyBackend, PtySize, SessionCallbacks, SpawnOptions};

const TIMEOUT: Duration = Duration::from_secs(20);

#[test]
fn checks_agents_with_the_users_shell() {
    let list = check_installed(&[OsString::from("CLAUDECODE")]).unwrap();
    let ids: Vec<_> = list.iter().map(|agent| agent.id).collect();
    assert_eq!(ids, ["claude", "codex", "agy", "gemini"]);
}

fn read_until(output: &Receiver<Vec<u8>>, seen: &mut String, wanted: &[&str]) {
    let deadline = Instant::now() + TIMEOUT;
    while !wanted.iter().any(|text| seen.contains(text)) {
        let left = deadline.saturating_duration_since(Instant::now());
        match output.recv_timeout(left) {
            Ok(bytes) => seen.push_str(&String::from_utf8_lossy(&bytes)),
            Err(_) => panic!("no {wanted:?} in:\n{seen}"),
        }
    }
}

#[test]
fn install_tab_shows_the_command_reports_and_becomes_a_shell() {
    let script = setup_script("claude", SetupAction::Update)
        .unwrap()
        .replace("claude update", "echo it-$((1+1))-ran");
    let size = PtySize::new(120, 30).unwrap();
    let mut options = SpawnOptions::shell_in(None, size);
    options.shell = Some(user_shell());
    options.args = shell_args();
    options.env.push((SCRIPT_VAR.to_owned(), script));

    let (sender, output) = mpsc::channel();
    let session = LocalPty
        .spawn(
            options,
            SessionCallbacks {
                on_output: Box::new(move |bytes| {
                    let _ = sender.send(bytes);
                }),
                on_exit: Box::new(|_| {}),
            },
        )
        .unwrap();
    let mut seen = String::new();
    read_until(&output, &mut seen, &["$ echo it-$((1+1))-ran"]);
    assert!(seen.contains("\x1b]7501;state=working:app=codedesk-setup\x1b\\"));
    read_until(&output, &mut seen, &["it-2-ran"]);
    // `error` where claude isn't installed (CI).
    let reports =
        ["done", "error"].map(|s| format!("\x1b]7501;state={s}:app=codedesk-setup\x1b\\"));
    read_until(&output, &mut seen, &[&reports[0], &reports[1]]);
    session
        .write(b"echo shell-$((40+2)) \"[$ATERMINAL_SETUP_SCRIPT]\"\r".to_vec())
        .unwrap();
    read_until(&output, &mut seen, &["shell-42 []"]);
    session.kill().unwrap();
}
