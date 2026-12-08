//! Connections shared by tabs, reconnecting, and terminals on a server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Client, FLOOD_BYTES, PASSWORD, Rules, Script, TestServer, host, new_key, typed};
use core_common::ConnectionId;
use core_pty::{
    ExitInfo, OutputSink, PtyBackend, PtySession, PtySize, SessionCallbacks, SpawnOptions,
};
use core_ssh::{
    AuthMethod, ConnectionEvents, ConnectionInfo, ConnectionManager, ConnectionState, Prompter,
    Question, RemotePty, SshError, SshHost,
};
use russh::MethodKind;
use russh::keys::PrivateKey;
use tokio::runtime::Handle;

const LIMIT: Duration = Duration::from_secs(20);

struct Events {
    states: Mutex<Vec<ConnectionState>>,
    names: Mutex<Vec<String>>,
    script: Arc<Script>,
}

impl ConnectionEvents for Events {
    fn state(&self, info: ConnectionInfo) {
        self.states.lock().unwrap().push(info.state);
        self.names.lock().unwrap().push(info.name);
    }
    fn prompter(&self, _: &SshHost) -> Arc<dyn Prompter> {
        Arc::clone(&self.script) as Arc<dyn Prompter>
    }
}

impl Events {
    async fn wait_for(&self, what: impl Fn(&[ConnectionState]) -> bool) {
        let deadline = Instant::now() + LIMIT;
        while !what(&self.states.lock().unwrap()) {
            let states = self.states.lock().unwrap().clone();
            assert!(Instant::now() < deadline, "{states:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    fn last(&self) -> ConnectionState {
        self.states.lock().unwrap().last().unwrap().clone()
    }
}

struct Setup {
    client: Client,
    host_key: PrivateKey,
    rules: Rules,
    server: Option<TestServer>,
    host: SshHost,
    events: Arc<Events>,
    manager: ConnectionManager,
}

/// A trusted server with password login; the password is typed once, not saved.
async fn setup(delays: &[u64]) -> Setup {
    let (client, host_key) = (Client::new(), new_key());
    let rules = Rules {
        methods: vec![MethodKind::Password],
        ..Rules::default()
    };
    let server = TestServer::start(host_key.clone(), rules.clone()).await;
    client.trust(&server, &host_key);
    let events = Arc::new(Events {
        states: Mutex::default(),
        names: Mutex::default(),
        script: Arc::new(Script::new([typed(PASSWORD, false)])),
    });
    let delays = delays.iter().map(|ms| Duration::from_millis(*ms)).collect();
    let manager = ConnectionManager::with_delays(
        client.connector(),
        Arc::clone(&events) as Arc<dyn ConnectionEvents>,
        delays,
    );
    Setup {
        host: host(&server, AuthMethod::Password),
        client,
        host_key,
        rules,
        server: Some(server),
        events,
        manager,
    }
}

impl Setup {
    async fn stop_server(&mut self) {
        self.server.take().unwrap().stop().await;
    }

    async fn start_server(&mut self, key: PrivateKey) {
        let rules = self.rules.clone();
        self.server = Some(TestServer::start_on(self.host.port, key, rules).await);
    }

    async fn terminal(&self, id: ConnectionId) -> Terminal {
        let pty = self.manager.pty(id, Handle::current()).unwrap();
        tokio::task::spawn_blocking(move || Terminal::start(&pty))
            .await
            .unwrap()
    }
}

struct Terminal {
    session: Box<dyn PtySession>,
    output: Receiver<Vec<u8>>,
    exit: Receiver<ExitInfo>,
}

impl Terminal {
    fn start(pty: &RemotePty) -> Self {
        let (output_tx, output) = channel();
        let (exit_tx, exit) = channel();
        let on_output: OutputSink = Box::new(move |bytes| {
            let _ = output_tx.send(bytes);
        });
        let callbacks = SessionCallbacks {
            on_output,
            on_exit: Box::new(move |info| {
                let _ = exit_tx.send(info);
            }),
        };
        let options = SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap());
        let session = pty.spawn(options, callbacks).unwrap();
        Self {
            session,
            output,
            exit,
        }
    }

    fn read_until(&self, wanted: &str) {
        let mut text = String::new();
        while !text.contains(wanted) {
            let bytes = self.output.recv_timeout(LIMIT).expect(&text);
            text.push_str(&String::from_utf8_lossy(&bytes));
        }
    }

    fn exit(&self) -> ExitInfo {
        self.exit.recv_timeout(LIMIT).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_shows_output_takes_input_resizes_and_exits() {
    let setup = setup(&[]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let terminal = setup.terminal(id).await;
    terminal.read_until("[xterm-256color 80x24]");
    terminal.session.write(b"hello".to_vec()).unwrap();
    terminal.read_until("hello");
    terminal
        .session
        .resize(PtySize::new(100, 30).unwrap())
        .unwrap();
    terminal.read_until("[100x30]");
    terminal.session.write(b"exit".to_vec()).unwrap();
    let exit = terminal.exit();
    assert_eq!((exit.code, exit.lost), (3, false));
}

/// Servers allow only a few channels: a refused terminal must not keep one.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_terminal_closes_its_channel() {
    let mut setup = setup(&[]).await;
    setup.rules.refuse_terminal = true;
    setup.stop_server().await;
    setup.start_server(setup.host_key.clone()).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let pty = setup.manager.pty(id, Handle::current()).unwrap();
    let options = SpawnOptions::shell_in(None, PtySize::new(80, 24).unwrap());
    let callbacks = SessionCallbacks {
        on_output: Box::new(|_| {}),
        on_exit: Box::new(|_| {}),
    };
    let started = tokio::task::spawn_blocking(move || pty.spawn(options, callbacks).is_ok());
    assert!(!started.await.unwrap());
    let closed = &setup.rules.closed_channels;
    let until = Instant::now() + LIMIT;
    while closed.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < until, "the channel is still open");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tabs_share_one_connection_and_close_alone() {
    let setup = setup(&[]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    assert_eq!(setup.manager.connect(setup.host.clone()).await.unwrap(), id);
    let (one, two) = (setup.terminal(id).await, setup.terminal(id).await);
    one.session.kill().unwrap();
    assert!(!one.exit().lost);
    two.session.write(b"still here".to_vec()).unwrap();
    two.read_until("still here");
}

/// More output than everything on the way can hold: the reader must wait for the UI,
/// and closing the tab must still work.
#[tokio::test(flavor = "multi_thread")]
async fn output_waits_for_the_ui() {
    let setup = setup(&[]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let terminal = setup.terminal(id).await;
    terminal.session.write(b"flood".to_vec()).unwrap();
    let mut seen = 0;
    while let Ok(bytes) = terminal.output.recv_timeout(Duration::from_secs(1)) {
        seen += bytes.len();
    }
    assert!(seen < FLOOD_BYTES, "{seen}");
    terminal.session.ack(seen);
    while seen < FLOOD_BYTES {
        let bytes = terminal.output.recv_timeout(LIMIT).unwrap();
        terminal.session.ack(bytes.len());
        seen += bytes.len();
    }
    terminal.session.write(b"flood".to_vec()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    terminal.session.kill().unwrap();
    terminal.exit();
}

#[tokio::test(flavor = "multi_thread")]
async fn reconnects_with_the_same_id_and_without_asking_again() {
    let mut setup = setup(&[50; 100]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let terminal = setup.terminal(id).await;
    setup.stop_server().await;
    assert!(terminal.exit().lost);
    setup
        .events
        .wait_for(|s| matches!(s.last(), Some(ConnectionState::Reconnecting { .. })))
        .await;
    let no_terminal = setup.manager.pty(id, Handle::current());
    assert!(matches!(no_terminal, Err(SshError::NotConnected)));
    setup.start_server(setup.host_key.clone()).await;
    setup
        .events
        .wait_for(|s| s.last() == Some(&ConnectionState::Connected))
        .await;
    setup.terminal(id).await.read_until("80x24");
    // Asked once, and never written to the keychain.
    assert_eq!(
        setup.events.script.asked(),
        [Question::Password { again: false }]
    );
    assert!(setup.client.saved().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_up_after_the_last_try_and_can_connect_again() {
    let mut setup = setup(&[10, 10]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    setup.stop_server().await;
    let gave_up = |s: &[ConnectionState]| {
        matches!(s.last(), Some(ConnectionState::Disconnected { error: Some(error) })
            if error.code == "ssh_unreachable")
    };
    setup.events.wait_for(gave_up).await;
    let tries = setup.events.states.lock().unwrap().clone();
    let second = ConnectionState::Reconnecting {
        attempt: 2,
        attempts: 2,
        wait_ms: 0,
    };
    assert!(tries.contains(&second));
    assert!(setup.manager.connect(setup.host.clone()).await.is_err());
    assert_eq!(setup.events.script.asked().len(), 1);
    assert!(gave_up(&[setup.events.last()]));
    assert!(setup.manager.pty(id, Handle::current()).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn retry_now_skips_the_waiting_time() {
    let mut setup = setup(&[3_600_000]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    setup.stop_server().await;
    setup.start_server(setup.host_key.clone()).await;
    setup
        .events
        .wait_for(|s| matches!(s.last(), Some(ConnectionState::Reconnecting { .. })))
        .await;
    setup.manager.retry_now(id);
    setup
        .events
        .wait_for(|s| s.last() == Some(&ConnectionState::Connected))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_identity_stops_the_reconnecting() {
    let mut setup = setup(&[50; 100]).await;
    setup.manager.connect(setup.host.clone()).await.unwrap();
    setup.stop_server().await;
    setup.events.script.push(core_ssh::Answer::No);
    setup.start_server(new_key()).await;
    setup
        .events
        .wait_for(|s| {
            matches!(s.last(), Some(ConnectionState::Disconnected { error: Some(error) })
                if error.code == "ssh_identity_changed")
        })
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_disconnect_or_cancel() {
    let mut setup = setup(&[3_600_000]).await;
    let over = ConnectionState::Disconnected { error: None };
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let terminal = setup.terminal(id).await;
    setup.manager.disconnect(id);
    terminal.exit();
    setup.events.wait_for(|s| s.last() == Some(&over)).await;

    // While connecting: a server that never answers the login.
    setup.stop_server().await;
    setup.rules.silent = true;
    setup.start_server(setup.host_key.clone()).await;
    let (manager, host) = (setup.manager.clone(), setup.host.clone());
    let connecting = tokio::spawn(async move { manager.connect(host).await });
    setup
        .events
        .wait_for(|s| s.last() == Some(&ConnectionState::Connecting))
        .await;
    let twice = setup.manager.connect(setup.host.clone()).await;
    assert!(matches!(twice, Err(SshError::AlreadyConnecting)));
    setup.manager.disconnect(id);
    let result = connecting.await.unwrap();
    assert!(matches!(result, Err(SshError::Cancelled)));
    assert_eq!(setup.events.last(), over);
}

/// An edited host must never open a terminal on its old server, and tabs of the old
/// server must never continue on the new one.
#[tokio::test(flavor = "multi_thread")]
async fn an_edited_host_gets_its_own_connection() {
    let setup = setup(&[10]).await;
    let old = setup.manager.connect(setup.host.clone()).await.unwrap();

    // Only the name or the login changed: the same server.
    let renamed = SshHost {
        name: "renamed".into(),
        auth: AuthMethod::Agent,
        ..setup.host.clone()
    };
    assert_eq!(setup.manager.connect(renamed).await.unwrap(), old);

    let other_key = new_key();
    let other = TestServer::start(other_key.clone(), setup.rules.clone()).await;
    setup.client.trust(&other, &other_key);
    let edited = SshHost {
        port: other.port,
        ..setup.host.clone()
    };
    setup.events.script.push(typed(PASSWORD, false));
    let new = setup.manager.connect(edited.clone()).await.unwrap();
    assert_ne!(new, old);
    // The old tabs go on.
    assert!(setup.manager.pty(old, Handle::current()).is_ok());

    // Also after the old connection was ended.
    setup.manager.disconnect(new);
    setup
        .events
        .wait_for(|states| matches!(states.last(), Some(ConnectionState::Disconnected { .. })))
        .await;
    assert_eq!(
        setup.manager.connect(setup.host.clone()).await.unwrap(),
        old
    );
    setup.events.script.push(typed(PASSWORD, false));
    assert_eq!(setup.manager.connect(edited).await.unwrap(), new);

    // Removing the host ends both.
    setup.manager.disconnect_host(setup.host.id);
    let deadline = Instant::now() + LIMIT;
    for id in [old, new] {
        while setup.manager.pty(id, Handle::current()).is_ok() {
            assert!(Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

/// Two quick clicks on "Reconnect now" skip one wait, not also the next one
/// (review 12.11b #4).
#[tokio::test(flavor = "multi_thread")]
async fn a_double_retry_now_skips_only_one_wait() {
    const TRIES: usize = 5;
    let waiting = |attempt| {
        move |s: &[ConnectionState]| {
            matches!(s.last(), Some(ConnectionState::Reconnecting { attempt: a, wait_ms, .. })
                if *a == attempt && *wait_ms > 0)
        }
    };
    for _ in 0..TRIES {
        let mut setup = setup(&[3_600_000, 3_600_000]).await;
        let id = setup.manager.connect(setup.host.clone()).await.unwrap();
        setup.stop_server().await;
        setup.events.wait_for(waiting(1)).await;
        setup.manager.retry_now(id);
        setup.manager.retry_now(id);
        // On a busy machine the second click can come during the second wait:
        // skipping that one is right, so this try says nothing.
        let late = setup
            .events
            .states
            .lock()
            .unwrap()
            .iter()
            .any(|state| matches!(state, ConnectionState::Reconnecting { attempt: 2, .. }));
        if late {
            continue;
        }
        setup.events.wait_for(waiting(2)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            waiting(2)(&[setup.events.last()]),
            "{:?}",
            setup.events.last()
        );
        return;
    }
    panic!("the two clicks never came close together");
}

/// An edit of the name or the login of a connected host is used at once, also when
/// it reconnects (review 12.11b #3).
#[tokio::test(flavor = "multi_thread")]
async fn an_edited_host_is_used_by_its_connection() {
    let mut setup = setup(&[50]).await;
    let id = setup.manager.connect(setup.host.clone()).await.unwrap();
    let edited = SshHost {
        name: "renamed".into(),
        auth: AuthMethod::Key {
            path: "/nonexistent/key".into(),
        },
        ..setup.host.clone()
    };
    assert_eq!(setup.manager.connect(edited).await.unwrap(), id);
    assert_eq!(
        setup.events.names.lock().unwrap().last().unwrap(),
        "renamed"
    );

    // The reconnect uses the key now; with the old password it would work.
    setup.stop_server().await;
    setup.start_server(setup.host_key.clone()).await;
    setup
        .events
        .wait_for(|s| {
            matches!(
                s.last(),
                Some(ConnectionState::Disconnected { error: Some(_) })
            )
        })
        .await;
}

/// A removed host's connections are forgotten: connecting again gives a new one
/// (review 12.11b #7).
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_host_leaves_no_connection_behind() {
    let setup = setup(&[3_600_000]).await;
    let over = ConnectionState::Disconnected { error: None };
    // Already disconnected, and still connected.
    let ended = setup.manager.connect(setup.host.clone()).await.unwrap();
    setup.manager.disconnect(ended);
    setup.events.wait_for(|s| s.last() == Some(&over)).await;
    setup.manager.disconnect_host(setup.host.id);
    setup.events.script.push(typed(PASSWORD, false));
    let live = setup.manager.connect(setup.host.clone()).await.unwrap();
    assert_ne!(live, ended);
    setup.manager.disconnect_host(setup.host.id);
    setup.events.wait_for(|s| s.last() == Some(&over)).await;
    setup.events.script.push(typed(PASSWORD, false));
    let again = setup.manager.connect(setup.host.clone()).await.unwrap();
    assert_ne!(again, live);
}
