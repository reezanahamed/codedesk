//! Starts the real `aterm-helper` in a home folder of its own and talks to it.
// Every test file uses only a part of this.
#![allow(dead_code, missing_docs, clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::BufReader;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use core_common::SessionId;
use core_helper_proto::{
    AttachFrom, ClientMessage, PROTOCOL_VERSION, ProgramExit, ServerMessage, SessionInfo,
    SpawnRequest, TerminalSize, read_message, skip_to_magic, write_message,
};
use rustix::process::{Pid, Signal, kill_process};
use tempfile::TempDir;

/// The program under test. `ATERM_TEST_HELPER` names another one, e.g. the static build.
pub fn program() -> String {
    std::env::var("ATERM_TEST_HELPER").unwrap_or_else(|_| env!("CARGO_BIN_EXE_aterm-helper").into())
}

pub const TIMEOUT: Duration = Duration::from_secs(10);
pub const SIZE: TerminalSize = TerminalSize { cols: 80, rows: 24 };

/// Waits until `check` finds something.
pub fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(start.elapsed() < TIMEOUT, "waited too long: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// A server of its own: a home folder and the daemons in it.
pub struct Server {
    pub home: TempDir,
}

impl Server {
    pub fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        Self { home }
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(program());
        command
            .args(args)
            .env("HOME", self.home.path())
            .env("SHELL", "/bin/sh");
        command
    }

    pub fn run_folder(&self) -> PathBuf {
        self.home.path().join(".aterm/run")
    }

    /// A file in the run folder, e.g. the one that ends in `.sock`.
    pub fn file(&self, ending: &str) -> Option<PathBuf> {
        let mut files = fs::read_dir(self.run_folder()).ok()?.flatten();
        files.find_map(|file| file.path().to_str()?.ends_with(ending).then(|| file.path()))
    }

    /// Running daemons of this home folder.
    pub fn daemons(&self) -> Vec<i32> {
        let home = format!("HOME={}", self.home.path().display());
        let has = |pid: i32, file: &str, text: &str| {
            let content = fs::read(format!("/proc/{pid}/{file}")).unwrap_or_default();
            content
                .split(|b| *b == 0)
                .any(|part| part == text.as_bytes())
        };
        let program = program();
        let pids = fs::read_dir("/proc").unwrap().flatten();
        pids.filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .filter(|pid| {
                has(*pid, "cmdline", &program)
                    && has(*pid, "cmdline", "daemon")
                    && has(*pid, "environ", &home)
            })
            .collect()
    }

    /// Ends the daemons without a chance to clean up.
    pub fn kill_daemons(&self) {
        for pid in self.daemons() {
            let _ = kill_process(Pid::from_raw(pid).unwrap(), Signal::KILL);
        }
    }

    /// An app that has said hello.
    pub fn connect(&self) -> App {
        let mut app = App::start(self);
        app.send(&ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
        });
        let hello = app.next();
        assert!(matches!(hello, ServerMessage::Hello { .. }), "{hello:?}");
        app
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.kill_daemons();
    }
}

/// Our side of `aterm-helper attach`.
pub struct App {
    process: Child,
    input: ChildStdin,
    messages: Receiver<ServerMessage>,
}

impl App {
    pub fn start(server: &Server) -> Self {
        let mut process = server
            .command(&["attach"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let (sender, messages) = mpsc::channel();
        thread::spawn(move || {
            if skip_to_magic(&mut output).is_err() {
                return;
            }
            while let Ok(Some(message)) = read_message(&mut output) {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        Self {
            process,
            input,
            messages,
        }
    }

    pub fn send(&mut self, message: &ClientMessage) {
        write_message(&mut self.input, message).unwrap();
    }

    pub fn next(&self) -> ServerMessage {
        self.messages.recv_timeout(TIMEOUT).expect("no message")
    }

    /// The next message, or `None` if nothing comes for a while.
    pub fn next_within(&self, time: Duration) -> Option<ServerMessage> {
        self.messages.recv_timeout(time).ok()
    }

    pub fn hung_up(&self) -> bool {
        self.messages.recv_timeout(TIMEOUT) == Err(mpsc::RecvTimeoutError::Disconnected)
    }

    /// Starts `script` with `sh`; doesn't show it yet.
    pub fn spawn(&mut self, script: &str) -> SessionId {
        let session = SessionId::new();
        self.send(&ClientMessage::Spawn(SpawnRequest {
            session,
            cwd: Some("/usr".into()),
            shell: Some("sh".into()),
            args: vec!["-c".into(), script.into()],
            env: vec![("FROM_APP".into(), "yes".into())],
            size: SIZE,
        }));
        assert_eq!(self.next(), ServerMessage::Spawned { session });
        session
    }

    pub fn attach(&mut self, session: SessionId, from: AttachFrom) -> Shown {
        self.send(&ClientMessage::Attach {
            session,
            from,
            size: SIZE,
        });
        match self.next() {
            ServerMessage::Attached { seq, prepare, .. } => Shown::new(session, seq, prepare),
            other => panic!("not attached: {other:?}"),
        }
    }

    /// Attaches without looking at what was shown before.
    pub fn attach_again(&mut self, session: SessionId) {
        self.send(&ClientMessage::Attach {
            session,
            from: AttachFrom::Start,
            size: SIZE,
        });
    }

    pub fn list(&mut self) -> Vec<SessionInfo> {
        self.send(&ClientMessage::List);
        loop {
            if let ServerMessage::Sessions(list) = self.next() {
                return list;
            }
        }
    }

    /// The network is gone: nobody says goodbye.
    pub fn vanish(mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// A session and what an app has seen of it.
pub struct Shown {
    pub session: SessionId,
    pub first: u64,
    pub prepare: Vec<u8>,
    pub output: Vec<u8>,
    pub exit: Option<ProgramExit>,
}

impl Shown {
    pub fn new(session: SessionId, first: u64, prepare: Vec<u8>) -> Self {
        Self {
            session,
            first,
            prepare,
            output: Vec::new(),
            exit: None,
        }
    }

    /// Number of the next byte.
    pub fn seq(&self) -> u64 {
        self.first + self.output.len() as u64
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.output).into_owned()
    }

    /// Checks that no byte is missing or comes twice.
    pub fn take(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Output { session, seq, data } => {
                assert_eq!((session, seq), (self.session, self.seq()));
                self.output.extend(data);
            }
            ServerMessage::Exit { session, exit } => {
                assert_eq!(session, self.session);
                self.exit = Some(exit);
            }
            ServerMessage::ProcessInfo { .. } => {}
            other => panic!("unexpected: {other:?}"),
        }
    }

    pub fn until_text(&mut self, app: &App, text: &str) {
        while !self.text().contains(text) {
            self.take(app.next());
        }
    }

    /// Reads to the end, draws everything.
    pub fn until_exit(&mut self, app: &mut App) -> ProgramExit {
        loop {
            if let Some(exit) = &self.exit {
                return exit.clone();
            }
            self.take(app.next());
            app.send(&ClientMessage::Ack {
                session: self.session,
                seq: self.seq(),
            });
        }
    }
}
