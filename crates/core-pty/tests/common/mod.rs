//! Shared by the integration tests: start a real program and watch it.
// Every test file uses only a part of this.
#![allow(dead_code, missing_docs, clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_common::SessionId;
use core_pty::{ExitInfo, LocalPty, PtySize, SessionManager, SpawnOptions};

pub const TIMEOUT: Duration = Duration::from_secs(10);

/// A started session plus everything it reported.
pub struct Probe {
    pub id: SessionId,
    pub output: Arc<Mutex<Vec<u8>>>,
    pub exit: Receiver<ExitInfo>,
}

impl Probe {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().unwrap()).into_owned()
    }

    pub fn wait_for_text(&self, needle: &str) {
        let start = Instant::now();
        while !self.text().contains(needle) {
            assert!(
                start.elapsed() < TIMEOUT,
                "no {needle:?} in output: {:?}",
                self.text()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn wait_exit(&self) -> ExitInfo {
        self.exit
            .recv_timeout(TIMEOUT)
            .expect("session did not exit")
    }
}

pub fn manager() -> SessionManager {
    SessionManager::new(Arc::new(LocalPty))
}

pub fn size(cols: u16, rows: u16) -> PtySize {
    PtySize::new(cols, rows).unwrap()
}

pub fn run(manager: &SessionManager, program: &str, args: &[&str]) -> Probe {
    let options = SpawnOptions {
        shell: Some(program.into()),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        cwd: None,
        env: Vec::new(),
        size: size(80, 24),
    };
    let output = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&output);
    let (exit_tx, exit) = mpsc::channel();
    let id = manager
        .spawn(
            options,
            Box::new(move |bytes| sink.lock().unwrap().extend_from_slice(&bytes)),
            Box::new(move |_id, info| exit_tx.send(info).unwrap()),
        )
        .unwrap();
    Probe { id, output, exit }
}

pub fn process_exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Wait until `check` passes for the session's foreground program.
pub fn wait_for_foreground(
    manager: &SessionManager,
    id: SessionId,
    check: impl Fn(&core_pty::ForegroundProcess) -> bool,
) -> core_pty::ForegroundProcess {
    let start = Instant::now();
    loop {
        if let Some(process) = manager.foreground(id).unwrap()
            && check(&process)
        {
            return process;
        }
        assert!(start.elapsed() < TIMEOUT, "foreground never matched");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Interactive bash with job control: commands get their own process group.
pub fn interactive_bash(manager: &SessionManager) -> Probe {
    run(manager, "bash", &["--norc", "--noprofile", "-i"])
}
