//! `SessionManager` with a fake backend (slow starts, like SSH in Phase 08).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use core_pty::{
    ExitInfo, ExitSink, PtyBackend, PtyError, PtySession, PtySize, SessionCallbacks,
    SessionManager, SpawnOptions,
};

const WAIT: Duration = Duration::from_secs(5);
const EXIT: ExitInfo = ExitInfo {
    code: 0,
    signal: None,
    lost: false,
    moved: false,
};

/// A session that ends when it is killed.
struct FakeSession(Mutex<Option<ExitSink>>);

impl PtySession for FakeSession {
    fn write(&self, _data: Vec<u8>) -> Result<(), PtyError> {
        Ok(())
    }
    fn resize(&self, _size: PtySize) -> Result<(), PtyError> {
        Ok(())
    }
    fn ack(&self, _bytes: usize) {}
    fn kill(&self) -> Result<(), PtyError> {
        if let Some(on_exit) = self.0.lock().unwrap().take() {
            on_exit(EXIT);
        }
        Ok(())
    }
    fn pid(&self) -> Option<u32> {
        None
    }
}

/// Starts wait for `go` while `slow` is set.
struct FakeBackend {
    slow: AtomicBool,
    exit_at_once: bool,
    started: Sender<()>,
    go: Mutex<Receiver<()>>,
}

impl PtyBackend for FakeBackend {
    fn spawn(
        &self,
        _options: SpawnOptions,
        callbacks: SessionCallbacks,
    ) -> Result<Box<dyn PtySession>, PtyError> {
        if self.slow.swap(false, Ordering::SeqCst) {
            self.started.send(()).unwrap();
            self.go.lock().unwrap().recv().unwrap();
        }
        let session = FakeSession(Mutex::new(Some(callbacks.on_exit)));
        if self.exit_at_once {
            session.kill()?;
        }
        Ok(Box::new(session))
    }
}

struct Setup {
    manager: SessionManager,
    started: Receiver<()>,
    go: Sender<()>,
}

fn setup(slow: bool, exit_at_once: bool) -> Setup {
    let (started_tx, started) = mpsc::channel();
    let (go, go_rx) = mpsc::channel();
    let manager = SessionManager::new(Arc::new(FakeBackend {
        slow: AtomicBool::new(slow),
        exit_at_once,
        started: started_tx,
        go: Mutex::new(go_rx),
    }));
    Setup {
        manager,
        started,
        go,
    }
}

fn spawn(manager: &SessionManager) -> Result<core_common::SessionId, PtyError> {
    let options = SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap());
    manager.spawn(options, Box::new(|_| {}), Box::new(|_, _| {}))
}

/// Run `body` on its own thread, so a blocked call fails the test instead of hanging it.
fn background<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(body()));
    rx
}

#[test]
fn a_slow_start_does_not_block_other_terminals() {
    let setup = setup(true, false);
    let slow_manager = setup.manager.clone();
    let slow = background(move || spawn(&slow_manager));
    setup.started.recv_timeout(WAIT).unwrap();

    let manager = setup.manager.clone();
    let other = background(move || {
        let id = spawn(&manager).unwrap();
        manager.write(id, b"x".to_vec())
    });
    let result = other.recv_timeout(Duration::from_secs(1));
    setup.go.send(()).unwrap();
    result.expect("blocked by the slow start").unwrap();
    let id = slow.recv_timeout(WAIT).unwrap().unwrap();
    setup.manager.write(id, b"x".to_vec()).unwrap();
}

#[test]
fn a_program_that_ends_during_its_start_is_not_kept() {
    let setup = setup(false, true);
    let manager = setup.manager.clone();
    let result = background(move || spawn(&manager));
    assert!(result.recv_timeout(WAIT).expect("deadlock").is_ok());
    assert!(setup.manager.is_empty());
}

#[test]
fn shutdown_also_ends_a_terminal_that_is_still_starting() {
    let setup = setup(true, false);
    let slow_manager = setup.manager.clone();
    let slow = background(move || spawn(&slow_manager));
    setup.started.recv_timeout(WAIT).unwrap();

    let manager = setup.manager.clone();
    let shutdown = background(move || manager.shutdown(WAIT));
    thread::sleep(Duration::from_millis(50));
    setup.go.send(()).unwrap();
    assert!(shutdown.recv_timeout(WAIT * 2).unwrap());
    let _ = slow.recv_timeout(WAIT).unwrap();
    assert!(setup.manager.is_empty());
}
