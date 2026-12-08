//! Sessions with and without an app.
#![allow(clippy::unwrap_used)]

mod common;

use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use common::{SIZE, Server, Shown, TIMEOUT, wait_for};
use core_common::SessionId;
use core_common::limits::{HELPER_RING_BUFFER_BYTES, PTY_FLOW_HIGH_WATERMARK_BYTES};
use core_helper_proto::{
    AttachFrom, ClientMessage, PROTOCOL_VERSION, ProblemKind, ServerMessage, TerminalSize,
    read_message, skip_to_magic, write_message,
};

#[test]
fn a_program_runs_and_ends() {
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("echo $FROM_APP $PWD $TERM; stty size; read x; echo got $x; exit 3");
    let mut shown = app.attach(session, AttachFrom::Seq(0));
    shown.until_text(&app, "yes /usr xterm-256color\r\n24 80\r\n");
    app.send(&ClientMessage::Input {
        session,
        data: b"hi\n".to_vec(),
    });
    let exit = shown.until_exit(&mut app);
    assert!(shown.text().contains("got hi"));
    assert_eq!((exit.code, exit.signal), (3, None));
}

#[test]
fn output_continues_exactly_after_the_connection_broke() {
    let server = Server::new();
    let mut app = server.connect();
    let count = "i=0; while [ $i -lt 400 ]; do i=$((i+1)); echo line $i; sleep 0.005; done";
    let session = app.spawn(count);
    let mut shown = app.attach(session, AttachFrom::Seq(0));
    for stop in ["line 50\r\n", "line 150\r\n"] {
        shown.until_text(&app, stop);
        app.vanish();
        // The program prints on meanwhile.
        std::thread::sleep(Duration::from_millis(100));
        app = server.connect();
        // `take` checks that the numbers fit together.
        let again = app.attach(session, AttachFrom::Seq(shown.seq()));
        assert_eq!((again.first, again.prepare), (shown.seq(), Vec::new()));
    }
    shown.until_exit(&mut app);
    let expected: String = (1..=400).map(|i| format!("line {i}\r\n")).collect();
    assert_eq!(shown.text(), expected);
}

#[test]
fn the_end_is_kept_for_an_app_that_was_away() {
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("echo bye; exit 7");
    wait_for("the end", || app.list().is_empty().then_some(()));
    app.vanish();
    let mut app = server.connect();
    let mut shown = app.attach(session, AttachFrom::Seq(0));
    assert_eq!(shown.until_exit(&mut app).code, 7);
    assert_eq!(shown.text(), "bye\r\n");
    // Forgotten on request.
    app.send(&ClientMessage::Kill { session });
    wait_for("forgetting", || {
        app.send(&ClientMessage::Attach {
            session,
            from: AttachFrom::Start,
            size: SIZE,
        });
        loop {
            match app.next() {
                ServerMessage::Problem { kind, .. } => {
                    assert_eq!(kind, ProblemKind::NotFound);
                    return Some(());
                }
                ServerMessage::Exit { .. } => return None,
                _ => {}
            }
        }
    });
}

#[test]
fn an_empty_terminal_gets_everything_and_the_program_draws_again() {
    let server = Server::new();
    let mut app = server.connect();
    let script = "trap 'echo size $(stty size)' WINCH; echo ready; while :; do sleep 0.02; done";
    let session = app.spawn(script);
    let mut shown = app.attach(session, AttachFrom::Seq(0));
    shown.until_text(&app, "ready");
    // Continuing is exact, so nothing has to be drawn again.
    app.vanish();
    let mut app = server.connect();
    app.attach(session, AttachFrom::Seq(shown.seq()));
    let quiet = app.next_within(Duration::from_millis(400));
    let is_output = matches!(quiet, Some(ServerMessage::Output { .. }));
    assert!(!is_output, "{quiet:?}");

    app.vanish();
    let mut app = server.connect();
    let mut shown = app.attach(session, AttachFrom::Start);
    assert_eq!(shown.first, 0);
    shown.until_text(&app, "size 24 80");
    assert!(shown.text().starts_with("ready"));
}

#[test]
fn another_app_takes_a_session_over() {
    let server = Server::new();
    let mut first = server.connect();
    let session = first.spawn("while read x; do echo got $x; done");
    first.attach(session, AttachFrom::Seq(0));
    let mut second = server.connect();
    let mut shown = second.attach(session, AttachFrom::Start);
    while first.next() != (ServerMessage::Detached { session }) {}

    // The first one can't type any more.
    for (app, text) in [(&mut first, "old\n"), (&mut second, "new\n")] {
        app.send(&ClientMessage::Input {
            session,
            data: text.into(),
        });
        std::thread::sleep(Duration::from_millis(50));
    }
    shown.until_text(&second, "got new");
    assert!(!shown.text().contains("got old"));

    // Attaching twice in the same app is not "detached".
    second.attach_again(session);
    second.send(&ClientMessage::List);
    loop {
        match second.next() {
            ServerMessage::Sessions(_) => break,
            message => assert_ne!(message, ServerMessage::Detached { session }),
        }
    }
}

#[test]
fn running_sessions_are_listed_until_they_are_killed() {
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("cd /tmp; echo hi; exec sleep 100");
    let other = app.spawn("sleep 100; true");
    let info = wait_for("sleep", || {
        let list = app.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].session, other, "oldest first");
        let info = list.into_iter().next()?;
        let name = info.foreground.as_ref().map(|f| f.name.clone());
        (name.as_deref() == Some("sleep")).then_some(info)
    });
    assert_eq!(info.session, session);
    assert_eq!(info.cwd.as_deref(), Some("/tmp"));
    assert!(!info.attached);
    assert!(!info.foreground.unwrap().is_shell);

    let shown = app.attach(session, AttachFrom::Start);
    wait_for("the program's name", || match app.next() {
        ServerMessage::ProcessInfo { foreground, .. } => Some(foreground.unwrap().name),
        _ => None,
    });
    assert!(app.list()[0].attached);
    app.send(&ClientMessage::Detach {
        session: shown.session,
    });
    assert!(!app.list()[0].attached);

    app.send(&ClientMessage::Kill { session });
    let left = app.list();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].session, other);
}

#[test]
fn a_program_waits_for_the_app_that_shows_it_but_not_without_one() {
    const BYTES: u64 = 6_000_000;
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("head -c 6000000 /dev/zero; exec sleep 100");
    let mut shown = app.attach(session, AttachFrom::Seq(0));
    // Nothing is drawn: it stops.
    while let Some(message) = app.next_within(Duration::from_millis(700)) {
        shown.take(message);
    }
    let paused = shown.output.len();
    assert!(paused > PTY_FLOW_HIGH_WATERMARK_BYTES, "{paused}");
    assert!(paused <= HELPER_RING_BUFFER_BYTES, "{paused}");
    // Nobody is there: it goes on, and the beginning is lost.
    app.vanish();
    let mut app = server.connect();
    wait_for("the end", || {
        let info = app.list().remove(0);
        let ended = info.foreground?.name == "sleep" && info.quiet_ms > 300;
        ended.then_some(())
    });
    let mut shown = app.attach(session, AttachFrom::Seq(shown.seq()));
    while shown.seq() < BYTES {
        shown.take(app.next());
    }
    assert_eq!(shown.seq(), BYTES);
    assert_eq!(shown.output.len(), HELPER_RING_BUFFER_BYTES);
}

/// Finding 6 of the review: it hung until the session was forgotten, an hour later.
#[test]
fn a_background_job_is_not_stuck_after_its_shell_has_ended() {
    let server = Server::new();
    let mut app = server.connect();
    // Prints until that fails, like in a terminal window that was closed.
    let job = "sleep 0.5; while echo busy; do :; done 2>/dev/null; : > $HOME/end";
    // The trap first: the shell's end must not kill the job before it has its own.
    app.spawn(&format!("trap '' HUP; ({job}) & exit"));
    let end = server.home.path().join("end");
    wait_for("the job", || end.exists().then_some(()));
}

/// A slow network: the program prints much more while the replay is still on its way.
/// The old output must wait for the app.
#[test]
fn a_busy_program_is_replayed_without_a_break() {
    let server = Server::new();
    let mut app = server.connect();
    let session = app.spawn("yes busy");
    wait_for("a full buffer", || {
        let shown = app.attach(session, AttachFrom::Start);
        std::mem::replace(&mut app, server.connect()).vanish();
        (shown.first > 0).then_some(())
    });

    // Straight to the socket, where nobody reads ahead for us.
    let mut socket = UnixStream::connect(server.file(".sock").unwrap()).unwrap();
    // A stop shows as a clear failure, not a hang (it failed once without its
    // message, 12.24b: every step says what it waited for).
    socket.set_read_timeout(Some(TIMEOUT)).unwrap();
    let hello = ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
    };
    write_message(&mut socket, &hello).unwrap();
    let attach = ClientMessage::Attach {
        session,
        from: AttachFrom::Start,
        size: SIZE,
    };
    write_message(&mut socket, &attach).unwrap();
    std::thread::sleep(Duration::from_millis(1000));

    let mut reader = BufReader::new(socket);
    skip_to_magic(&mut reader).expect("the helper's start");
    let mut next = || {
        read_message(&mut reader)
            .expect("a message from the helper in time")
            .expect("the helper hung up")
    };
    let hello = next();
    assert!(matches!(hello, ServerMessage::Hello { .. }), "{hello:?}");
    let attached = next();
    let ServerMessage::Attached { seq, .. } = attached else {
        panic!("not attached: {attached:?}");
    };
    let mut shown = Shown::new(session, seq, Vec::new());
    // More than the replay: also what was printed while nobody was reading. `take`
    // refuses a second "attached" and checks the numbers.
    while shown.output.len() < HELPER_RING_BUFFER_BYTES + PTY_FLOW_HIGH_WATERMARK_BYTES / 2 {
        shown.take(next());
    }
}

#[test]
fn wrong_requests_are_answered() {
    let server = Server::new();
    let mut app = server.connect();
    let session = SessionId::new();
    let problem = |app: &mut common::App, message: &ClientMessage| {
        app.send(message);
        match app.next() {
            ServerMessage::Problem { session, kind, .. } => (session, kind),
            other => panic!("{other:?}"),
        }
    };
    let found = problem(&mut app, &ClientMessage::Kill { session });
    assert_eq!(found, (Some(session), ProblemKind::NotFound));

    let request = |session, shell: &str, rows| {
        ClientMessage::Spawn(core_helper_proto::SpawnRequest {
            session,
            cwd: None,
            shell: Some(shell.into()),
            args: Vec::new(),
            env: Vec::new(),
            size: TerminalSize { cols: 80, rows },
        })
    };
    let missing = request(session, "/no/such/program", 24);
    let found = problem(&mut app, &missing);
    assert_eq!(found, (Some(session), ProblemKind::SpawnFailed));
    let found = problem(&mut app, &request(session, "sh", 0));
    assert_eq!(found, (Some(session), ProblemKind::Invalid));

    let running = app.spawn("sleep 100");
    let found = problem(&mut app, &request(running, "sh", 24));
    assert_eq!(found, (Some(running), ProblemKind::AlreadyExists));
}

#[test]
fn another_protocol_version_is_told_ours_and_hung_up() {
    let server = Server::new();
    let mut app = common::App::start(&server);
    app.send(&ClientMessage::Hello {
        protocol: PROTOCOL_VERSION + 1,
    });
    match app.next() {
        ServerMessage::Hello { protocol, version } => {
            assert_eq!(protocol, PROTOCOL_VERSION);
            assert_eq!(version, env!("CARGO_PKG_VERSION"));
        }
        other => panic!("{other:?}"),
    }
    assert!(app.hung_up(), "still there after {TIMEOUT:?}");
}
