//! Integration tests with real PTYs and real programs (`sh`, `cat`, `sleep`).
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::{TIMEOUT, interactive_bash, manager, process_exists, run, size, wait_for_foreground};
use core_common::SessionId;
use core_common::limits::{PTY_FLOW_HIGH_WATERMARK_BYTES, PTY_READ_BUFFER_BYTES};
use core_pty::{PtyError, SpawnOptions};

#[test]
fn echo_hello_gives_output_and_exit_zero() {
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", "echo hello"]);
    let exit = probe.wait_exit();
    assert_eq!(exit.code, 0);
    // Exit is reported only after the last output.
    assert!(probe.text().contains("hello"), "output: {:?}", probe.text());
    assert!(manager.is_empty(), "exited session must be removed");
}

#[test]
fn exit_code_is_reported() {
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", "exit 3"]);
    assert_eq!(probe.wait_exit().code, 3);
}

#[test]
fn terminal_env_is_set() {
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", "echo \"$TERM/$COLORTERM\""]);
    probe.wait_exit();
    assert!(probe.text().contains("xterm-256color/truecolor"));
}

#[test]
fn every_session_knows_its_own_id() {
    let manager = manager();
    for _ in 0..2 {
        let probe = run(&manager, "sh", &["-c", "echo \"<$CODEDESK_SESSION_ID>\""]);
        probe.wait_exit();
        assert!(probe.text().contains(&format!("<{}>", probe.id)));
    }
}

#[test]
fn inherited_terminal_and_claude_markers_do_not_leak() {
    // Meaningful when the tests run inside another terminal or Claude Code
    // (which sets CLAUDECODE / CLAUDE_CODE_*); trivially true elsewhere.
    let manager = manager();
    let probe = run(&manager, "env", &[]);
    probe.wait_exit();
    let names: Vec<String> = probe
        .text()
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.to_owned()))
        .collect();
    let inside_claude = std::env::var_os(core_pty::env::CLAUDE_SESSION_MARKER).is_some();
    for name in &names {
        assert!(
            !core_pty::env::is_removed(std::ffi::OsStr::new(name), inside_claude),
            "{name} leaked into the session"
        );
    }
    assert!(
        names.iter().any(|name| name == "PATH"),
        "normal vars must stay"
    );
}

#[test]
fn input_reaches_the_program() {
    let manager = manager();
    let probe = run(&manager, "cat", &[]);
    manager.write(probe.id, b"ping\n".to_vec()).unwrap();
    probe.wait_for_text("ping");
    manager.kill(probe.id).unwrap();
    probe.wait_exit();
}

#[test]
fn resize_changes_the_terminal_size() {
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", "read line; stty size"]);
    manager.resize(probe.id, size(100, 30)).unwrap();
    manager.write(probe.id, b"\n".to_vec()).unwrap();
    probe.wait_exit();
    assert!(
        probe.text().contains("30 100"),
        "output: {:?}",
        probe.text()
    );
}

#[test]
fn kill_ends_the_program_and_reaps_it() {
    let manager = manager();
    let probe = run(&manager, "sleep", &["30"]);
    let pid = manager.pid(probe.id).unwrap().unwrap();
    manager.kill(probe.id).unwrap();
    let exit = probe.wait_exit();
    assert!(exit.signal.is_some(), "expected a signal, got {exit:?}");
    assert!(!process_exists(pid), "process {pid} still exists (zombie?)");
    assert!(matches!(
        manager.write(probe.id, Vec::new()),
        Err(PtyError::NotFound(_))
    ));
}

#[test]
fn kill_forces_programs_that_ignore_hangup() {
    let manager = manager();
    // `exec` so the program that ignores SIGHUP is the session's own process.
    let probe = run(
        &manager,
        "sh",
        &["-c", "trap '' HUP; echo ready; exec sleep 30"],
    );
    probe.wait_for_text("ready");
    let pid = manager.pid(probe.id).unwrap().unwrap();
    manager.kill(probe.id).unwrap();
    let exit = probe.wait_exit();
    assert_eq!(exit.signal.as_deref(), Some("Killed"), "{exit:?}");
    assert!(!process_exists(pid));
}

#[test]
fn reading_pauses_until_the_ui_acknowledges() {
    let manager = manager();
    let total = 8 * PTY_FLOW_HIGH_WATERMARK_BYTES;
    let probe = run(
        &manager,
        "sh",
        &["-c", &format!("head -c {total} /dev/zero | tr '\\0' x")],
    );
    // Without acks the reader stops near the watermark (plus one read buffer).
    std::thread::sleep(Duration::from_millis(500));
    let limit = PTY_FLOW_HIGH_WATERMARK_BYTES + PTY_READ_BUFFER_BYTES;
    assert!(probe.output.lock().unwrap().len() <= limit);
    assert!(probe.exit.try_recv().is_err(), "must still be running");

    // Acknowledge everything that arrives → the program can finish.
    let start = Instant::now();
    let mut acked = 0;
    while probe.exit.try_recv().is_err() {
        assert!(start.elapsed() < TIMEOUT, "did not finish after acks");
        let received = probe.output.lock().unwrap().len();
        if received > acked {
            // The session may have exited between the check and the ack.
            let _ = manager.ack(probe.id, received - acked);
            acked = received;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(probe.output.lock().unwrap().len(), total);
}

/// A program that prints more than the UI has drawn and then exits by itself: the
/// rest waits in the terminal, and must still reach the UI (it is busy, no acks).
#[test]
fn the_last_output_of_a_program_that_ended_is_not_lost() {
    let manager = manager();
    let total = PTY_FLOW_HIGH_WATERMARK_BYTES + 8 * 1024;
    let probe = run(
        &manager,
        "sh",
        &["-c", &format!("head -c {total} /dev/zero | tr '\\0' x")],
    );
    probe.wait_exit();
    assert_eq!(probe.output.lock().unwrap().len(), total);
}

#[test]
fn shutdown_kills_every_session() {
    let manager = manager();
    let probes: Vec<_> = (0..3).map(|_| run(&manager, "sleep", &["30"])).collect();
    assert_eq!(manager.len(), 3);
    assert!(manager.shutdown(TIMEOUT));
    assert!(manager.is_empty());
    for probe in probes {
        probe.wait_exit();
    }
}

#[test]
fn spawn_of_a_missing_program_fails_cleanly() {
    let manager = manager();
    let options = SpawnOptions {
        shell: Some("/no/such/program".into()),
        ..SpawnOptions::shell_in(None, size(80, 24))
    };
    let result = manager.spawn(options, Box::new(|_| {}), Box::new(|_, _| {}));
    assert!(matches!(result, Err(PtyError::Spawn(_))), "{result:?}");
    assert!(manager.is_empty());
}

#[test]
fn unknown_session_is_not_found() {
    let manager = manager();
    let id = SessionId::new();
    assert!(matches!(manager.kill(id), Err(PtyError::NotFound(_))));
    assert!(matches!(
        manager.resize(id, size(10, 10)),
        Err(PtyError::NotFound(_))
    ));
}

#[test]
fn foreground_process_follows_the_running_program() {
    let manager = manager();
    // Interactive bash with job control: commands get their own process group.
    let probe = interactive_bash(&manager);
    // Wait for the name too: between fork and exec the new process still has the
    // name of the program that started it (here: this test).
    wait_for_foreground(&manager, probe.id, |p| p.is_shell && p.name == "bash");

    manager.write(probe.id, b"sleep 2\n".to_vec()).unwrap();
    // Also here the name comes only with the exec.
    let sleep = wait_for_foreground(&manager, probe.id, |p| !p.is_shell && p.name == "sleep");
    assert!(!sleep.is_shell);

    // Back at the prompt after `sleep` ends.
    wait_for_foreground(&manager, probe.id, |p| p.is_shell);
    manager.kill(probe.id).unwrap();
    probe.wait_exit();
}

#[test]
fn foreground_monitor_reports_changes() {
    let manager = manager();
    let (tx, rx) = mpsc::channel();
    let mut monitor = core_pty::ForegroundMonitor::start(
        manager.clone(),
        Duration::from_millis(20),
        Box::new(move |id, process| {
            let _ = tx.send((id, process.map(|p| p.name)));
        }),
    )
    .unwrap();
    let probe = interactive_bash(&manager);
    let wait_name = |name: &str| loop {
        let (id, got) = rx.recv_timeout(TIMEOUT).expect("no foreground change");
        if id == probe.id && got.as_deref() == Some(name) {
            break;
        }
    };
    wait_name("bash");
    manager.write(probe.id, b"sleep 1\n".to_vec()).unwrap();
    wait_name("sleep");
    wait_name("bash");
    monitor.stop();
    manager.kill(probe.id).unwrap();
    probe.wait_exit();
}

#[test]
fn foreground_finds_the_rest_of_a_pipeline() {
    let manager = manager();
    let probe = interactive_bash(&manager);
    // `true` leads the process group and is gone at once.
    manager
        .write(probe.id, b"true | sleep 20\n".to_vec())
        .unwrap();
    let process = wait_for_foreground(&manager, probe.id, |p| p.name == "sleep");
    assert!(!process.is_shell);
    assert!(process_exists(process.pid.unwrap()));
    manager.kill(probe.id).unwrap();
    probe.wait_exit();
}

#[test]
fn a_program_started_with_exec_is_not_the_shell() {
    let manager = manager();
    let probe = interactive_bash(&manager);
    // Another shell is still a shell: nothing is lost by closing.
    manager.write(probe.id, b"exec sh\n".to_vec()).unwrap();
    let shell = wait_for_foreground(&manager, probe.id, |p| p.name == "sh");
    assert!(shell.is_shell);

    manager
        .write(probe.id, b"exec sleep 20\n".to_vec())
        .unwrap();
    let program = wait_for_foreground(&manager, probe.id, |p| p.name == "sleep");
    assert_eq!(program.pid.unwrap(), shell.pid.unwrap());
    assert!(!program.is_shell, "closing would lose the program");
    manager.kill(probe.id).unwrap();
    probe.wait_exit();
}
