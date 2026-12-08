//! Sessions and an app at the other end of a socket, without a daemon.

use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::thread;

use core_common::limits::{HELPER_STALL_TIMEOUT, PTY_FLOW_HIGH_WATERMARK_BYTES};
use core_helper_proto::{AttachFrom, ServerMessage, TerminalSize, read_message};

use super::*;
use crate::connection::Connection;

const SIZE: TerminalSize = TerminalSize { cols: 80, rows: 24 };
const TIMEOUT: Duration = Duration::from_secs(10);

fn start(script: &str) -> Arc<Session> {
    Session::start(SpawnRequest {
        session: SessionId::new(),
        cwd: None,
        shell: Some("sh".into()),
        args: vec!["-c".into(), script.into()],
        env: Vec::new(),
        size: SIZE,
    })
    .unwrap()
}

/// The daemon's side, and the app's.
fn connection() -> (Arc<Connection>, BufReader<UnixStream>) {
    let (ours, app) = UnixStream::pair().unwrap();
    app.set_read_timeout(Some(TIMEOUT)).unwrap();
    let connection = Arc::new(Connection::new(1, ours).unwrap());
    (connection, BufReader::new(app))
}

fn wait_for(session: &Session, check: impl Fn(&State) -> bool) {
    let start = Instant::now();
    while !check(&session.lock()) {
        assert!(start.elapsed() < TIMEOUT, "waited too long");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Finding 1 of the review: drawing a replay didn't count, only new output did.
#[test]
fn an_app_that_draws_a_long_replay_is_not_stalled() {
    let session = start("yes");
    let full = HELPER_RING_BUFFER_BYTES as u64;
    wait_for(&session, |state| state.ring.end() > 2 * full);
    let (connection, app) = connection();
    session
        .attach(&connection, AttachFrom::Start, SIZE)
        .unwrap();
    let begin = session.lock().ring.start();
    // Nobody reads: the program prints as much as it may, then waits.
    let paused = PTY_FLOW_HIGH_WATERMARK_BYTES as u64;
    wait_for(&session, |state| state.ring.end() - state.released > paused);

    let now = Instant::now();
    for round in 0..4 {
        session.check(now + round * HELPER_STALL_TIMEOUT);
        assert!(session.is_shown_by(&connection), "round {round}");
        // Far below what the program waits for.
        session.drawn(&connection, begin + 1000 * u64::from(round + 1));
    }
    let quiet = now + 4 * HELPER_STALL_TIMEOUT;
    session.check(quiet);
    assert!(session.is_shown_by(&connection));
    session.check(quiet + HELPER_STALL_TIMEOUT);
    assert!(!session.is_shown_by(&connection));
    drop(app);
    session.kill().unwrap();
}

/// Finding 2: a message that waited for its turn came after the new "attached".
#[test]
fn nothing_old_comes_after_attaching_again() {
    let session = start("stty -echo; echo ready; cat");
    let (connection, mut app) = connection();
    let mut next = || read_message::<ServerMessage>(&mut app).unwrap().unwrap();
    wait_for(&session, |state| state.ring.end() >= 7);
    session
        .attach(&connection, AttachFrom::Seq(7), SIZE)
        .unwrap();
    assert!(matches!(next(), ServerMessage::Attached { seq: 7, .. }));

    let turn = connection.hold();
    session.input(b"again\n".to_vec()).unwrap();
    // The first viewer has taken the output and waits for its turn.
    wait_for(&session, |state| {
        let viewer = state.viewer.as_ref().unwrap();
        state.ring.end() > 7 && viewer.next_seq == state.ring.end()
    });
    session
        .attach(&connection, AttachFrom::Seq(7), SIZE)
        .unwrap();
    drop(turn);
    assert!(matches!(next(), ServerMessage::Attached { seq: 7, .. }));
    let ServerMessage::Output { seq: 7, data, .. } = next() else {
        panic!("not the output");
    };
    assert_eq!(data, b"again\r\n");
    session.kill().unwrap();
    // Nothing comes twice.
    assert!(matches!(next(), ServerMessage::Exit { .. }));
}
