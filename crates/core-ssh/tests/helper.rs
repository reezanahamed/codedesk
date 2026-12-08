//! The real `aterm-helper` on a real OpenSSH server with a home folder of its own.
//! Skipped if there is no `sshd` (see `common::sshd`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::sshd::{Events, LIMIT, Sshd, sshd_program};
use common::{Client, Script, new_key};
use core_common::{ConnectionId, SessionId};
use core_pty::{
    ExitInfo, PtyBackend, PtyError, PtySession, PtySize, SessionCallbacks, SpawnOptions,
};
use core_ssh::{
    Answer, ConnectionEvents, ConnectionManager, HelperBinary, HelperState, Question,
    RunningSession, SshHost, Wanted,
};
use sha2::{Digest, Sha256};
use tokio::runtime::Handle;

/// The helper as it is now, built for this computer.
fn helper(sha256: Option<&'static str>) -> &'static [HelperBinary] {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--package", "helper"])
        .args(["--message-format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let messages = String::from_utf8(output.stdout).unwrap();
    let executable = messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|message| Some(message["executable"].as_str()?.to_owned()))
        .expect("the helper can't be built");
    let bytes: &'static [u8] = std::fs::read(executable).unwrap().leak();
    let digest = Sha256::digest(bytes);
    let right: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Vec::leak(vec![HelperBinary {
        arch: std::env::consts::ARCH,
        sha256: sha256.unwrap_or(right.leak()),
        bytes,
    }])
}

struct Setup {
    server: Sshd,
    home: tempfile::TempDir,
    /// Holds the link that is `$HOME` on the server (`Setup::linked`).
    _link: Option<tempfile::TempDir>,
    client: Client,
    host: SshHost,
}

impl Setup {
    async fn new() -> Option<Self> {
        Self::start(false).await
    }

    /// `$HOME` on the server is a link to the home folder (common: `/home` → `/data/home`).
    async fn linked() -> Option<Self> {
        Self::start(true).await
    }

    async fn start(linked: bool) -> Option<Self> {
        let Some(program) = sshd_program() else {
            println!("skipped: no sshd");
            return None;
        };
        let (key, client) = (new_key(), Client::new());
        let home = tempfile::tempdir().unwrap();
        let link = linked.then(|| tempfile::tempdir().unwrap());
        let home_there = match &link {
            Some(dir) => {
                let path = dir.path().join("home");
                std::os::unix::fs::symlink(home.path(), &path).unwrap();
                path
            }
            None => home.path().to_owned(),
        };
        let server = Sshd::new(program, &key, Some(&home_there));
        server.wait_until_up().await;
        Some(Self {
            host: server.host(&client, &key),
            server,
            home,
            _link: link,
            client,
        })
    }

    /// Another app with its answers to the questions.
    fn app(&self, helpers: &'static [HelperBinary], answers: &[Answer]) -> App {
        let events = Arc::new(Events {
            helpers,
            states: Mutex::default(),
            helpers_seen: Mutex::default(),
            script: Arc::new(Script::new(answers.iter().cloned())),
        });
        let manager = ConnectionManager::with_delays(
            self.client.connector(),
            Arc::clone(&events) as Arc<dyn ConnectionEvents>,
            vec![Duration::from_millis(100); 100],
        );
        App { events, manager }
    }

    fn bin(&self) -> PathBuf {
        self.home.path().join(".aterm/bin")
    }

    fn installed(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(self.bin()).into_iter().flatten();
        files.map(|file| file.unwrap().path()).collect()
    }

    /// Processes of the helper in our home folder.
    fn kill_daemons(&self) {
        let bin = self.bin().display().to_string();
        let _ = Command::new("pkill").args(["-KILL", "-f", &bin]).status();
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        // First: an app that is still connected would start the next daemon.
        self.server.stop();
        self.kill_daemons();
    }
}

struct App {
    events: Arc<Events>,
    manager: ConnectionManager,
}

impl App {
    async fn terminal(&self, id: ConnectionId, session: SessionId, wanted: Wanted) -> Terminal {
        self.try_terminal(id, session, wanted).await.unwrap()
    }

    async fn try_terminal(
        &self,
        id: ConnectionId,
        session: SessionId,
        wanted: Wanted,
    ) -> Result<Terminal, PtyError> {
        let (news_tx, news) = channel();
        let (replay_tx, exit_tx) = (news_tx.clone(), news_tx.clone());
        let on_replay = Arc::new(move |replays| {
            let _ = replay_tx.send(News::Replay(replays));
        });
        let callbacks = SessionCallbacks {
            on_output: Box::new(move |bytes| {
                let _ = news_tx.send(News::Output(bytes));
            }),
            on_exit: Box::new(move |info| {
                let _ = exit_tx.send(News::Exit(info));
            }),
        };
        let runtime = Handle::current();
        let pty = self
            .manager
            .helper_pty(id, runtime, session, wanted, on_replay)
            .unwrap();
        let options = SpawnOptions {
            shell: Some("sh".into()),
            ..SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap())
        };
        tokio::task::spawn_blocking(move || pty.spawn(options, callbacks))
            .await
            .unwrap()
            .map(|session| Terminal {
                session,
                news,
                text: String::new(),
                replays: Vec::new(),
            })
    }

    async fn list(&self, id: ConnectionId) -> Vec<RunningSession> {
        self.manager.running_sessions(id).await.unwrap()
    }

    fn helper(&self) -> HelperState {
        self.events
            .helpers_seen
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    }
}

enum News {
    Output(Vec<u8>),
    Replay(bool),
    Exit(ExitInfo),
}

struct Terminal {
    session: Box<dyn PtySession>,
    news: Receiver<News>,
    text: String,
    replays: Vec<bool>,
}

impl Terminal {
    fn type_line(&self, line: &str) {
        let line = format!("{line}\n").into_bytes();
        self.session.write(line).unwrap();
    }

    fn read_until(&mut self, wanted: &str) {
        while !self.text.contains(wanted) {
            match self.news.recv_timeout(LIMIT) {
                Ok(News::Output(bytes)) => self.text.push_str(&String::from_utf8_lossy(&bytes)),
                Ok(News::Replay(replays)) => self.replays.push(replays),
                Ok(News::Exit(exit)) => panic!("{exit:?} after {:?}", self.text),
                Err(_) => panic!("{wanted:?} is missing in {:?}", self.text),
            }
        }
    }

    fn exit(&self) -> ExitInfo {
        loop {
            if let News::Exit(exit) = self.news.recv_timeout(LIMIT).unwrap() {
                return exit;
            }
        }
    }
}

async fn wait_for(what: &str, mut check: impl AsyncFnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !check().await {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn remove_ends_the_kept_programs_and_deletes_the_folder() {
    let Some(setup) = Setup::new().await else {
        return;
    };
    let app = setup.app(helper(None), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    assert_eq!(app.helper(), HelperState::Active);
    let mut shown = app.terminal(id, SessionId::new(), Wanted::New).await;
    shown.type_line("echo ready");
    shown.read_until("ready");
    let bin = setup.bin().display().to_string();
    let running = || {
        Command::new("pgrep")
            .args(["-f", &bin])
            .status()
            .unwrap()
            .success()
    };
    assert!(running());

    app.manager.remove_helper(id).await.unwrap();
    assert_eq!(app.helper(), HelperState::Declined);
    assert!(!setup.home.path().join(".aterm").exists());
    let exit = shown.exit();
    assert!(!exit.lost && !exit.moved, "{exit:?}");
    wait_for("the daemon ends", async || !running()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn remove_finds_the_daemon_when_home_is_a_link() {
    let Some(setup) = Setup::linked().await else {
        return;
    };
    let app = setup.app(helper(None), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    let mut shown = app.terminal(id, SessionId::new(), Wanted::New).await;
    shown.type_line("echo ready");
    shown.read_until("ready");
    let bin = setup.bin().display().to_string();
    let running = || {
        Command::new("pgrep")
            .args(["-f", &bin])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(running(), "the daemon runs from the real path");

    app.manager.remove_helper(id).await.unwrap();
    assert!(!setup.home.path().join(".aterm").exists());
    shown.exit();
    wait_for("the daemon ends", async || !running()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_remove_changes_nothing() {
    let Some(mut setup) = Setup::new().await else {
        return;
    };
    let app = setup.app(helper(None), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    let mut shown = app.terminal(id, SessionId::new(), Wanted::New).await;
    shown.type_line("echo ready");
    shown.read_until("ready");

    // Prints while the connection is down: shown after the reconnect.
    shown.type_line("sleep 1; echo after-$((1+1))");
    setup.server.stop();
    assert!(app.manager.remove_helper(id).await.is_err());
    assert!(setup.home.path().join(".aterm").exists());
    setup.server.start_again();
    app.events.connected(2).await;
    // The terminal wasn't given up: it comes back like after any break.
    shown.read_until("after-2");
    shown.type_line("echo still-here");
    shown.read_until("still-here");
    assert_eq!(app.helper(), HelperState::Active);
}

#[tokio::test(flavor = "multi_thread")]
async fn is_installed_once_after_asking_and_only_for_the_user() {
    let Some(setup) = Setup::new().await else {
        return;
    };
    let helpers = helper(None);
    let refused = setup.app(helpers, &[Answer::Yes, Answer::No]);
    let id = refused.manager.connect(setup.host.clone()).await.unwrap();
    assert_eq!(refused.helper(), HelperState::Declined);
    assert!(!setup.home.path().join(".aterm").exists());
    // Asked again only if the user wants it.
    refused.events.script.push(Answer::Yes);
    refused.manager.install_helper(id).await.unwrap();
    assert_eq!(refused.helper(), HelperState::Active);

    let files = setup.installed();
    assert_eq!(files.len(), 1, "{files:?}");
    for path in [&setup.home.path().join(".aterm"), &setup.bin(), &files[0]] {
        let mode = path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{path:?}");
    }

    // No question any more, also not for another version or a damaged file. While the
    // old program runs, so it can't just be written over.
    let shell = SessionId::new();
    let mut terminal = refused.terminal(id, shell, Wanted::New).await;
    std::fs::remove_file(&files[0]).unwrap();
    std::fs::write(&files[0], "damaged").unwrap();
    let next = setup.app(helpers, &[]);
    next.manager.connect(setup.host.clone()).await.unwrap();
    assert_eq!(next.helper(), HelperState::Active);
    assert_eq!(std::fs::read(&files[0]).unwrap(), helpers[0].bytes);
    assert_eq!(setup.installed(), files);
    let asked = refused.events.script.asked();
    assert!(matches!(asked[1], Question::InstallHelper { bytes } if bytes > 0));
    terminal.type_line("echo still=$((1+1))");
    terminal.read_until("still=2");
    terminal.session.kill().unwrap();
    terminal.exit();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_checksum_never_runs() {
    let Some(setup) = Setup::new().await else {
        return;
    };
    let wrong = "0000000000000000000000000000000000000000000000000000000000000000";
    let app = setup.app(helper(Some(wrong)), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    let HelperState::Unavailable { message } = app.helper() else {
        panic!("{:?}", app.helper());
    };
    assert!(message.contains("damaged"), "{message}");
    assert!(setup.installed().is_empty());
    assert!(!setup.home.path().join(".aterm/run").exists());
    // Plain terminals work.
    assert!(app.manager.pty(id, Handle::current()).is_ok());
    let refused = app.try_terminal(id, SessionId::new(), Wanted::New).await;
    assert!(refused.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn terminals_outlive_the_connection() {
    let Some(mut setup) = Setup::new().await else {
        return;
    };
    let app = setup.app(helper(None), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    let mut terminal = app.terminal(id, SessionId::new(), Wanted::New).await;
    terminal.type_line("echo $TERM; i=0; while [ $i -lt 100 ]; do i=$((i+1)); echo n$i.; sleep 0.02; done; read x; echo got=$x; stty size");
    terminal.read_until("n5.");
    assert!(terminal.text.contains("xterm-256color"));
    assert!(terminal.replays.is_empty(), "a new terminal has no replay");

    setup.server.stop();
    wait_for("the app notices", async || {
        app.manager.pty(id, Handle::current()).is_err()
    })
    .await;
    terminal
        .session
        .resize(PtySize::new(101, 33).unwrap())
        .unwrap();
    // Longer than the program needs.
    tokio::time::sleep(Duration::from_secs(3)).await;
    setup.server.start_again();
    app.events.connected(2).await;

    terminal.read_until("n100.");
    for number in 1..=100 {
        let times = terminal.text.matches(&format!("n{number}.")).count();
        assert_eq!(times, 1, "n{number} in {:?}", terminal.text);
    }
    terminal.type_line("hello");
    terminal.read_until("33 101");
    assert!(terminal.text.contains("got=hello"));
    assert_eq!(terminal.replays, [true, false]);
    terminal.type_line("exit 5");
    let exit = terminal.exit();
    assert_eq!((exit.code, exit.lost, exit.moved), (5, false, false));
    // The server was told that nobody wants to hear of it any more.
    assert_eq!(app.list(id).await, []);
}

#[tokio::test(flavor = "multi_thread")]
async fn terminals_can_be_left_found_opened_and_stopped() {
    let Some(setup) = Setup::new().await else {
        return;
    };
    let helpers = helper(None);
    let first = setup.app(helpers, &[Answer::Yes, Answer::Yes]);
    let id = first.manager.connect(setup.host.clone()).await.unwrap();
    let (kept, idle) = (SessionId::new(), SessionId::new());
    let mut terminal = first.terminal(id, kept, Wanted::New).await;
    terminal.type_line("cd /usr; echo before=$((1+1)); exec sleep 600");
    terminal.read_until("before=2");
    wait_for("the program is known", async || {
        terminal
            .session
            .foreground()
            .is_some_and(|program| program.name == "sleep" && program.pid.is_none())
    })
    .await;
    assert_eq!(first.list(id).await, [], "shown here");
    let shell = first.terminal(id, idle, Wanted::New).await;
    wait_for("the shell is known", async || {
        shell.session.foreground().is_some_and(|p| p.is_shell)
    })
    .await;

    // The app quits: the program runs on, the idle shell doesn't.
    terminal.session.quit().unwrap();
    shell.session.quit().unwrap();
    assert_eq!(terminal.exit().code, 0);
    // Closing the tab afterwards must not end it.
    terminal.session.kill().unwrap();
    shell.exit();
    first.manager.shutdown().await;

    let second = setup.app(helpers, &[]);
    let id = second.manager.connect(setup.host.clone()).await.unwrap();
    wait_for("the idle shell ends", async || {
        second.list(id).await.len() == 1
    })
    .await;
    let list = second.list(id).await;
    assert_eq!(list[0].session_id, kept);
    assert_eq!(list[0].program.as_deref(), Some("sleep"));
    assert_eq!(list[0].folder.as_deref(), Some("/usr"));
    let mut opened = second.terminal(id, kept, Wanted::Running).await;
    opened.read_until("before=2");
    while opened.replays.len() < 2 {
        let Ok(News::Replay(replays)) = opened.news.recv_timeout(LIMIT) else {
            continue;
        };
        opened.replays.push(replays);
    }
    assert_eq!(opened.replays, [true, false]);

    // A third app takes it over, then stops it.
    let third = setup.app(helpers, &[]);
    let other = third.manager.connect(setup.host.clone()).await.unwrap();
    assert!(third.list(other).await[0].elsewhere);
    let taken = third.terminal(other, kept, Wanted::Running).await;
    assert!(opened.exit().moved);
    taken.session.detach().unwrap();
    third.manager.stop_session(other, kept).unwrap();
    wait_for("stopped", async || third.list(other).await.is_empty()).await;
    // For a moment its end can still be fetched.
    wait_for("forgotten", async || {
        third
            .try_terminal(other, kept, Wanted::Running)
            .await
            .is_err()
    })
    .await;
}

/// The helper's daemon dies, the connection doesn't.
#[tokio::test(flavor = "multi_thread")]
async fn a_dead_daemon_ends_its_terminals_and_is_started_again() {
    let Some(setup) = Setup::new().await else {
        return;
    };
    let app = setup.app(helper(None), &[Answer::Yes, Answer::Yes]);
    let id = app.manager.connect(setup.host.clone()).await.unwrap();
    let terminal = app.terminal(id, SessionId::new(), Wanted::New).await;
    setup.kill_daemons();
    assert!(
        !terminal.exit().lost,
        "only a new connection starts a shell"
    );
    let mut next = app.terminal(id, SessionId::new(), Wanted::New).await;
    next.type_line("echo again=$((1+1))");
    next.read_until("again=2");
    next.session.kill().unwrap();
    next.exit();
}
