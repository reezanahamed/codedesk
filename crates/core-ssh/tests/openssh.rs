//! Against a real OpenSSH server, started by the test as the current user on
//! 127.0.0.1 with keys of its own. Skipped if there is no `sshd`
//! (`ATERMINAL_TEST_SSHD` can name one).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

mod common;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::sshd::{Events, LIMIT, Sshd, sshd_program};
use common::{Client, Script, new_key};
use core_pty::{ExitInfo, PtyBackend, PtySession, PtySize, SessionCallbacks, SpawnOptions};
use core_ssh::{Answer, ConnectionEvents, ConnectionManager, Question};
use tokio::runtime::Handle;

struct Terminal {
    session: Box<dyn PtySession>,
    output: Receiver<Vec<u8>>,
    exit: Receiver<ExitInfo>,
}

impl Terminal {
    async fn start(
        manager: &ConnectionManager,
        id: core_common::ConnectionId,
        options: SpawnOptions,
    ) -> Self {
        let pty = manager.pty(id, Handle::current()).unwrap();
        let (output_tx, output) = channel();
        let (exit_tx, exit) = channel();
        let callbacks = SessionCallbacks {
            on_output: Box::new(move |bytes| {
                let _ = output_tx.send(bytes);
            }),
            on_exit: Box::new(move |info| {
                let _ = exit_tx.send(info);
            }),
        };
        let session = tokio::task::spawn_blocking(move || pty.spawn(options, callbacks).unwrap())
            .await
            .unwrap();
        Self {
            session,
            output,
            exit,
        }
    }

    fn type_line(&self, line: &str) {
        self.session
            .write(format!("{line}\r").into_bytes())
            .unwrap();
    }

    fn read_until(&self, wanted: &str) -> String {
        let mut text = String::new();
        while !text.contains(wanted) {
            match self.output.recv_timeout(LIMIT) {
                Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                Err(_) => panic!("{wanted:?} is missing in {text:?}"),
            }
        }
        text
    }
}

fn shell() -> SpawnOptions {
    SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_real_openssh_server() {
    let Some(program) = sshd_program() else {
        println!("skipped: no sshd");
        return;
    };
    let (key, client) = (new_key(), Client::new());
    let mut server = Sshd::new(program, &key, None);
    server.wait_until_up().await;
    let host = server.host(&client, &key);
    let events = Arc::new(Events {
        helpers: &[],
        states: Mutex::default(),
        helpers_seen: Mutex::default(),
        script: Arc::new(Script::new([Answer::Yes])),
    });
    let manager = ConnectionManager::with_delays(
        client.connector(),
        Arc::clone(&events) as Arc<dyn ConnectionEvents>,
        vec![Duration::from_millis(100); 100],
    );
    let id = manager.connect(host).await.unwrap();
    let asked = events.script.asked();
    assert!(matches!(asked[..], [Question::TrustHost { .. }]));

    // The time to the server and back (status bar): this computer, so short.
    let round_trip = manager.round_trip(id).await.unwrap();
    assert!(round_trip < LIMIT, "{round_trip:?}");

    // Shell, size, colors, exit code. `$((…))` so that the echo of the input never matches.
    let terminal = Terminal::start(&manager, id, shell()).await;
    terminal.type_line("echo sum=$((40+2)) $TERM");
    terminal.read_until("sum=42 xterm-256color");
    terminal
        .session
        .resize(PtySize::new(101, 33).unwrap())
        .unwrap();
    terminal.type_line("sleep 0.2; stty size");
    terminal.read_until("33 101");
    terminal.type_line("exit 5");
    let exit = terminal.exit.recv_timeout(LIMIT).unwrap();
    assert_eq!((exit.code, exit.lost), (5, false));

    // A tab opened in a folder on the server.
    let folder = tempfile::tempdir().unwrap();
    let folder_path = folder.path().canonicalize().unwrap();
    let size = PtySize::new(80, 24).unwrap();
    let options = SpawnOptions::shell_in(Some(folder_path.clone()), size);
    let terminal = Terminal::start(&manager, id, options).await;
    terminal.type_line("echo \"at:$(pwd)\"");
    terminal.read_until(&format!("at:{}", folder_path.display()));
    terminal.session.kill().unwrap();
    terminal.exit.recv_timeout(LIMIT).unwrap();

    // How an install tab starts.
    let script = "printf 'it'\\''s \\\\ %s\\n' \"run=$((1+1))\"; exit 7";
    let install = SpawnOptions {
        shell: Some("sh".into()),
        args: vec![
            "-c".into(),
            r#"exec "${SHELL:-/bin/sh}" -lic "$0""#.into(),
            "exec sh -c \"$SCRIPT\"".into(),
        ],
        env: vec![("SCRIPT".into(), script.into())],
        ..shell()
    };
    let terminal = Terminal::start(&manager, id, install).await;
    terminal.read_until(r"it's \ run=2");
    assert_eq!(terminal.exit.recv_timeout(LIMIT).unwrap().code, 7);

    // Closing a tab ends its program.
    let terminal = Terminal::start(&manager, id, shell()).await;
    let pid_file = server.dir.path().join("pid");
    terminal.type_line(&format!(
        "sh -c 'echo $$ > {}; echo ready=$((1+1)); exec sleep 600'",
        pid_file.display()
    ));
    terminal.read_until("ready=2");
    let pid = std::fs::read_to_string(pid_file).unwrap();
    let process = PathBuf::from(format!("/proc/{}", pid.trim().parse::<u32>().unwrap()));
    assert!(process.exists());
    terminal.session.kill().unwrap();
    terminal.exit.recv_timeout(LIMIT).unwrap();
    let deadline = Instant::now() + LIMIT;
    while process.exists() {
        assert!(Instant::now() < deadline, "the program still runs");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The server restarts.
    let terminal = Terminal::start(&manager, id, shell()).await;
    server.stop();
    assert!(terminal.exit.recv_timeout(LIMIT).unwrap().lost);
    server.start_again();
    events.connected(2).await;
    let terminal = Terminal::start(&manager, id, shell()).await;
    terminal.type_line("echo back=$((2+3))");
    terminal.read_until("back=5");
    terminal.session.kill().unwrap();
    manager.shutdown().await;
    assert!(matches!(
        manager.round_trip(id).await,
        Err(core_ssh::SshError::NotConnected)
    ));
}
