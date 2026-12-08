//! Closing a terminal: what must end, what must be left alone, what must not be
//! lost. Real PTYs and real programs.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{TIMEOUT, interactive_bash, manager, process_exists, run, wait_for_foreground};
use core_common::limits::PTY_FLOW_HIGH_WATERMARK_BYTES;

/// Ends a process that a test left running on purpose.
struct Cleanup(u32);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::process::Command::new("kill")
            .args(["-9", &self.0.to_string()])
            .status();
    }
}

/// Programs whose parent is gone are reaped by init a moment later.
fn gone_soon(pid: u32) -> bool {
    (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        !process_exists(pid)
    })
}

fn wait_for_pid(file: &Path) -> u32 {
    let start = Instant::now();
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if let Some(pid) = text.strip_suffix('\n') {
            return pid.parse().unwrap();
        }
        assert!(start.elapsed() < TIMEOUT, "no pid in {}", file.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

const IGNORES_HANGUP: &[u8] = b"sh -c 'trap \"\" HUP; exec sleep 60'\n";

#[test]
fn kill_ends_a_foreground_program_that_ignores_hangup() {
    let manager = manager();
    let probe = interactive_bash(&manager);
    manager.write(probe.id, IGNORES_HANGUP.to_vec()).unwrap();
    let program = wait_for_foreground(&manager, probe.id, |p| p.name == "sleep");
    let _cleanup = Cleanup(program.pid.unwrap());

    manager.kill(probe.id).unwrap();
    probe.wait_exit();
    assert!(
        gone_soon(program.pid.unwrap()),
        "the program outlived its tab"
    );
}

#[test]
fn shutdown_waits_until_foreground_programs_are_gone() {
    let manager = manager();
    let probe = interactive_bash(&manager);
    manager.write(probe.id, IGNORES_HANGUP.to_vec()).unwrap();
    let program = wait_for_foreground(&manager, probe.id, |p| p.name == "sleep");
    let _cleanup = Cleanup(program.pid.unwrap());

    // The app exits right after this, and our threads with it.
    assert!(manager.shutdown(TIMEOUT));
    assert!(
        gone_soon(program.pid.unwrap()),
        "the program outlived the app"
    );
}

#[test]
fn kill_leaves_detached_programs_and_other_tabs_alone() {
    let manager = manager();
    let other = run(&manager, "sleep", &["60"]);
    let other_pid = manager.pid(other.id).unwrap().unwrap();
    let probe = interactive_bash(&manager);
    let dir = tempfile::tempdir().unwrap();
    // `setsid` programs have no terminal to print to: they write their pid to a file.
    let detach = |start: &str| {
        let file = dir.path().join(start);
        let path = file.display();
        let line = format!(
            "{start} sh -c 'echo $$ > {path}; exec sleep 60' </dev/null >/dev/null 2>&1 &\n"
        );
        manager.write(probe.id, line.into_bytes()).unwrap();
        Cleanup(wait_for_pid(&file))
    };
    let nohup = detach("nohup");
    let setsid = detach("setsid");
    manager.write(probe.id, IGNORES_HANGUP.to_vec()).unwrap();
    let program = wait_for_foreground(&manager, probe.id, |p| p.name == "sleep");
    let _cleanup = Cleanup(program.pid.unwrap());

    manager.kill(probe.id).unwrap();
    probe.wait_exit();
    // Longer than the grace period, so a late force-kill would show.
    std::thread::sleep(Duration::from_millis(800));
    assert!(process_exists(nohup.0), "nohup program was killed");
    assert!(process_exists(setsid.0), "setsid program was killed");
    assert!(process_exists(other_pid), "another tab was killed");
    manager.kill(other.id).unwrap();
    other.wait_exit();
}

#[test]
fn kill_lets_a_program_finish_its_cleanup_while_the_ui_is_behind() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("saved");
    let bytes = 2 * PTY_FLOW_HIGH_WATERMARK_BYTES;
    let print = format!("head -c {bytes} /dev/zero | tr '\\0' x");
    let script = format!(
        "trap '{}; echo saved > {}; exit 0' HUP; {print}; while :; do sleep 0.02; done",
        print.replace('\'', "\""),
        saved.display()
    );
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", &script]);
    // Nothing is acknowledged: the reader pauses and the program blocks.
    std::thread::sleep(Duration::from_millis(300));

    manager.kill(probe.id).unwrap();
    let exit = probe.wait_exit();
    assert_eq!((exit.code, exit.signal), (0, None));
    assert!(saved.exists(), "the program could not save its state");
}

#[test]
fn last_output_of_a_closing_foreground_program_arrives() {
    let manager = manager();
    let probe = interactive_bash(&manager);
    // bash ends at once; the program needs longer than the normal exit wait.
    // The hang-up can come twice (from the app and from bash). Without the inner trap
    // the cleanup could run twice and take longer than the grace period.
    let line = b"sh -c 'trap \"trap \\\"\\\" HUP; sleep 0.3; echo BY\"\"E; exit\" HUP; echo REA\"\"DY; while :; do sleep 0.02; done'\n";
    manager.write(probe.id, line.to_vec()).unwrap();
    probe.wait_for_text("READY");

    manager.kill(probe.id).unwrap();
    probe.wait_exit();
    assert!(probe.text().contains("BYE"), "output: {:?}", probe.text());
}

#[test]
fn ending_a_session_never_presses_enter() {
    let dir = tempfile::tempdir().unwrap();
    let answered = dir.path().join("answered");
    // The shell ends; a program it started still waits for an answer.
    let script = format!(
        "exec 3<&0; (trap '' HUP; read a <&3 && echo yes > {}) & sleep 0.1",
        answered.display()
    );
    let manager = manager();
    let probe = run(&manager, "sh", &["-c", &script]);
    probe.wait_exit();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!answered.exists(), "the question was answered by closing");
}
