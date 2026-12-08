//! `Connection`: one app that talks to the daemon.

use std::io::{BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use core_helper_proto::{
    ClientMessage, MAGIC, PROTOCOL_VERSION, ProblemKind, ProtoError, ServerMessage, SpawnRequest,
    read_message, write_message,
};
use core_pty::PtyError;

use crate::session::Session;
use crate::sessions::{Problem, Sessions};

/// The sending side, shared by everything that has something to say.
pub struct Connection {
    number: u64,
    /// Locked for one message at a time.
    writer: Mutex<UnixStream>,
    /// The same socket, for closing it while someone is stuck in `writer`.
    socket: UnixStream,
}

impl Connection {
    /// `number` must be different for every connection.
    pub fn new(number: u64, socket: UnixStream) -> std::io::Result<Self> {
        Ok(Self {
            number,
            writer: Mutex::new(socket.try_clone()?),
            socket,
        })
    }

    /// Is it the same one?
    pub fn is(&self, other: &Self) -> bool {
        self.number == other.number
    }

    /// Waits until the message is sent. `false`: the app is gone.
    pub fn send(&self, message: &ServerMessage) -> bool {
        self.send_if(message, || true)
    }

    /// Like `send`, but asks `is_wanted` when it is our turn; `false` also if it isn't.
    /// `is_wanted` may lock a session, so never send with a locked session.
    pub fn send_if(&self, message: &ServerMessage, is_wanted: impl FnOnce() -> bool) -> bool {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        is_wanted() && write_message(&mut *writer, message).is_ok()
    }

    /// Keeps everybody from sending until the result is dropped.
    #[cfg(test)]
    pub fn hold(&self) -> std::sync::MutexGuard<'_, UnixStream> {
        self.writer.lock().unwrap()
    }

    /// Hangs up; ends everybody who waits for this app.
    pub fn close(&self) {
        // Fails only if it is closed already.
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

/// Talks to one app until it leaves. Its sessions run on.
pub fn serve(number: u64, socket: UnixStream, sessions: &Arc<Sessions>) -> Result<(), ProtoError> {
    let mut reader = BufReader::new(socket.try_clone()?);
    let connection = Arc::new(Connection::new(number, socket)?);
    let result = talk(&mut reader, &connection, sessions);
    connection.close();
    sessions.detach_all(&connection);
    result
}

fn talk(
    reader: &mut BufReader<UnixStream>,
    connection: &Arc<Connection>,
    sessions: &Arc<Sessions>,
) -> Result<(), ProtoError> {
    (&connection.socket).write_all(MAGIC)?;
    let Some(ClientMessage::Hello { protocol }) = read_message(reader)? else {
        return Ok(());
    };
    connection.send(&ServerMessage::Hello {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    });
    if protocol != PROTOCOL_VERSION {
        return Ok(());
    }
    while let Some(message) = read_message(reader)? {
        if let Some(answer) = handle(message, connection, sessions)
            && !connection.send(&answer)
        {
            break;
        }
    }
    Ok(())
}

fn handle(
    message: ClientMessage,
    connection: &Arc<Connection>,
    sessions: &Arc<Sessions>,
) -> Option<ServerMessage> {
    let (session, result) = match message {
        ClientMessage::Hello { .. } => {
            let twice = Problem::new(ProblemKind::Invalid, "Hello came twice");
            (None, Err(twice))
        }
        ClientMessage::List => return Some(ServerMessage::Sessions(sessions.list())),
        ClientMessage::Spawn(request) => {
            let session = request.session;
            (Some(session), spawn(request, connection, sessions))
        }
        ClientMessage::Attach {
            session,
            from,
            size,
        } => {
            let attached = sessions
                .get(session)
                .and_then(|found| Ok(found.attach(connection, from, size)?));
            (Some(session), attached)
        }
        ClientMessage::Kill { session } => {
            let killed = sessions.get(session).and_then(|found| Ok(found.kill()?));
            (Some(session), killed)
        }
        ClientMessage::Detach { session } => {
            if let Ok(found) = sessions.get(session) {
                found.detach(connection);
            }
            return None;
        }
        // The rest only counts from the app that shows the session. It can have lost it
        // a moment ago: that is not a mistake, so there is no answer.
        ClientMessage::Input { session, data } => {
            let found = sessions.shown_by(session, connection)?;
            (Some(session), found.input(data).map_err(Problem::from))
        }
        ClientMessage::Resize { session, size } => {
            let found = sessions.shown_by(session, connection)?;
            (
                Some(session),
                found.resize(connection, size).map_err(Problem::from),
            )
        }
        ClientMessage::Ack { session, seq } => {
            sessions.get(session).ok()?.drawn(connection, seq);
            return None;
        }
    };
    Some(result.err()?.into_message(session))
}

/// Answers when the program runs. On a thread of its own: the other sessions of this app
/// must not wait for a slow start.
fn spawn(
    request: SpawnRequest,
    connection: &Arc<Connection>,
    sessions: &Arc<Sessions>,
) -> Result<(), Problem> {
    let session = request.session;
    sessions.reserve(session)?;
    let (connection, starting) = (Arc::clone(connection), Arc::clone(sessions));
    let thread = thread::Builder::new().name("spawn".into()).spawn(move || {
        let answer = match starting.fill(session, Session::start(request)) {
            Ok(()) => ServerMessage::Spawned { session },
            Err(problem) => problem.into_message(Some(session)),
        };
        connection.send(&answer);
    });
    match thread {
        Ok(_) => Ok(()),
        Err(error) => sessions.fill(session, Err(PtyError::Spawn(error.to_string()))),
    }
}
