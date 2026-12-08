//! A background job keeps the terminal open after its shell has exited. The session
//! must still end and give back its threads and the terminal. Alone in this file:
//! it counts the open terminals and threads of the whole test process.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{manager, run};

/// Open `/dev/ptmx` handles of this process.
fn open_terminals() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
        .filter(|target| target.as_os_str() == "/dev/ptmx" || target.starts_with("/dev/pts/ptmx"))
        .count()
}

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").unwrap().count()
}

#[test]
fn a_background_job_does_not_keep_the_session() {
    let manager = manager();
    let (terminals, threads_before) = (open_terminals(), threads());
    // Like `nohup`: the job survives its shell and keeps the terminal open. The shell
    // ends only after the job ignores the hang-up (else the kernel's would end it).
    let script = "f=$(mktemp -u); mkfifo \"$f\"; \
        (trap '' HUP; echo > \"$f\"; exec sleep 30) & \
        read _ < \"$f\"; rm \"$f\"; echo \"job $!.\"";
    let probe = run(&manager, "sh", &["-c", script]);
    probe.wait_for_text(".");
    assert!(open_terminals() > terminals && threads() > threads_before);
    let text = probe.text();
    let job = text
        .split_whitespace()
        .nth(1)
        .unwrap()
        .trim_end_matches('.');
    let job = job.parse::<i32>().unwrap();
    let job_pid = rustix::process::Pid::from_raw(job).unwrap();
    probe.wait_exit();
    let until = Instant::now() + Duration::from_secs(5);
    while open_terminals() > terminals || threads() > threads_before {
        assert!(
            Instant::now() < until,
            "terminals {} (before {terminals}), threads {} (before {threads_before})",
            open_terminals(),
            threads()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        Path::new(&format!("/proc/{job}")).exists(),
        "the job must still run"
    );
    rustix::process::kill_process(job_pid, rustix::process::Signal::KILL).unwrap();
}
