//! The messages. Their order and fields are the wire format: see [`crate::PROTOCOL_VERSION`].

use core_common::SessionId;
use serde::{Deserialize, Serialize};

/// From the app to the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Always first. Never change this message: it must work between all versions.
    Hello {
        /// [`crate::PROTOCOL_VERSION`] of the app.
        protocol: u32,
    },
    /// Start a program. Its output is kept from the first byte: attach after `Spawned`.
    /// Other requests are answered meanwhile; a start can take long (a dead network drive).
    Spawn(SpawnRequest),
    /// Show a session here. An app that shows it already is detached.
    Attach {
        /// Which one.
        session: SessionId,
        /// Where its output starts.
        from: AttachFrom,
        /// The size of the terminal here.
        size: TerminalSize,
    },
    /// Stop showing a session; its program runs on.
    Detach {
        /// Which one.
        session: SessionId,
    },
    /// Keyboard input, at most `HELPER_CHUNK_BYTES` at once.
    Input {
        /// Where to.
        session: SessionId,
        /// What was typed.
        data: Vec<u8>,
    },
    /// The terminal here has a new size.
    Resize {
        /// Which one.
        session: SessionId,
        /// The new size.
        size: TerminalSize,
    },
    /// Output was drawn. Without this the program is paused after some megabytes.
    Ack {
        /// Which one.
        session: SessionId,
        /// Everything before this number was drawn.
        seq: u64,
    },
    /// Which sessions are running? Answer: [`ServerMessage::Sessions`].
    List,
    /// End a program, or forget one that has ended.
    Kill {
        /// Which one.
        session: SessionId,
    },
}

/// From the helper to the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    /// Answer to `Hello`. Never change this message: it must work between all versions.
    /// After a different protocol version the helper closes the connection.
    Hello {
        /// [`crate::PROTOCOL_VERSION`] of the helper.
        protocol: u32,
        /// Version of the helper's daemon, e.g. `0.5.0`.
        version: String,
    },
    /// The program is running.
    Spawned {
        /// Which one.
        session: SessionId,
    },
    /// The session is shown here now; its output follows. Ignore what comes for this session
    /// between the request and this message: it was on its way before. Comes again if the app was so
    /// slow that output it needed is gone.
    Attached {
        /// Which one.
        session: SessionId,
        /// Number of the first byte that follows. Later than the wanted one if that
        /// output is gone: then clear the terminal before drawing.
        seq: u64,
        /// Output before this number was printed before this message: a replay. Questions
        /// in it (terminals answer some by themselves) are old and must not be answered.
        end: u64,
        /// Draw this first; not counted. Turns on what the lost output had turned on
        /// (paste mode, mouse, ...).
        prepare: Vec<u8>,
    },
    /// The session isn't shown here any more: another app has taken it over.
    Detached {
        /// Which one.
        session: SessionId,
    },
    /// Output of a program.
    Output {
        /// Which one.
        session: SessionId,
        /// Number of the first byte in `data`.
        seq: u64,
        /// The bytes.
        data: Vec<u8>,
    },
    /// The program has ended; all its output was sent before.
    Exit {
        /// Which one.
        session: SessionId,
        /// How it ended.
        exit: ProgramExit,
    },
    /// Answer to `List`.
    Sessions(Vec<SessionInfo>),
    /// Another program is in the foreground (only for sessions shown here).
    ProcessInfo {
        /// Which one.
        session: SessionId,
        /// `None` = not known.
        foreground: Option<Foreground>,
        /// Milliseconds since its last output.
        quiet_ms: u64,
    },
    /// A request failed.
    Problem {
        /// What it was about.
        session: Option<SessionId>,
        /// What went wrong.
        kind: ProblemKind,
        /// The same for people.
        message: String,
    },
}

/// What to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnRequest {
    /// Chosen by the app, so it finds the session again if the answer gets lost.
    pub session: SessionId,
    /// Start folder; `None` = home.
    pub cwd: Option<String>,
    /// Program; `None` = the login shell.
    pub shell: Option<String>,
    /// Arguments for `shell`.
    pub args: Vec<String>,
    /// More environment variables.
    pub env: Vec<(String, String)>,
    /// First size of the terminal.
    pub size: TerminalSize,
}

/// Where the output of an attached session starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachFrom {
    /// An empty terminal: everything the helper still has.
    Start,
    /// A terminal that has drawn everything before this number.
    Seq(u64),
}

/// Columns and rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramExit {
    /// Exit code.
    pub code: u32,
    /// Name of the signal that ended it.
    pub signal: Option<String>,
}

/// The program a terminal's keyboard goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Foreground {
    /// Short name, e.g. `claude`.
    pub name: String,
    /// Only the session's shell is there.
    pub is_shell: bool,
}

/// A running session. Times are durations: the clocks of two computers differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// Its id.
    pub session: SessionId,
    /// The folder its shell is in now.
    pub cwd: Option<String>,
    /// `None` = not known.
    pub foreground: Option<Foreground>,
    /// Milliseconds since it was started.
    pub running_ms: u64,
    /// Milliseconds since its last output.
    pub quiet_ms: u64,
    /// An app shows it right now.
    pub attached: bool,
}

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProblemKind {
    /// No such session (any more).
    NotFound,
    /// The id of a new session is already used.
    AlreadyExists,
    /// The program couldn't be started.
    SpawnFailed,
    /// Too many sessions.
    TooMany,
    /// The request makes no sense, e.g. a terminal of zero columns.
    Invalid,
    /// The program is still being started: try again later.
    Starting,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PROTOCOL_VERSION, read_message, write_message};

    const ID: &str = "00112233-4455-6677-8899-aabbccddeeff";

    fn id() -> SessionId {
        ID.parse().unwrap()
    }

    const SIZE: TerminalSize = TerminalSize { cols: 80, rows: 24 };

    fn client_messages() -> Vec<ClientMessage> {
        let session = id();
        vec![
            ClientMessage::Hello {
                protocol: PROTOCOL_VERSION,
            },
            ClientMessage::Spawn(SpawnRequest {
                session,
                cwd: Some("/srv/shop".into()),
                shell: None,
                args: vec!["-l".into()],
                env: vec![("A".into(), "b".into())],
                size: SIZE,
            }),
            ClientMessage::Attach {
                session,
                from: AttachFrom::Seq(300),
                size: SIZE,
            },
            ClientMessage::Detach { session },
            ClientMessage::Input {
                session,
                data: vec![3, 0xff],
            },
            ClientMessage::Resize {
                session,
                size: SIZE,
            },
            ClientMessage::Ack { session, seq: 1 },
            ClientMessage::List,
            ClientMessage::Kill { session },
        ]
    }

    fn server_messages() -> Vec<ServerMessage> {
        let session = id();
        let foreground = Some(Foreground {
            name: "claude".into(),
            is_shell: false,
        });
        vec![
            ServerMessage::Hello {
                protocol: PROTOCOL_VERSION,
                version: "0.5.0".into(),
            },
            ServerMessage::Spawned { session },
            ServerMessage::Attached {
                session,
                seq: 5,
                end: 9,
                prepare: b"\x1b[?2004h".to_vec(),
            },
            ServerMessage::Detached { session },
            ServerMessage::Output {
                session,
                seq: u64::MAX,
                data: vec![0, 1, 2],
            },
            ServerMessage::Exit {
                session,
                exit: ProgramExit {
                    code: 1,
                    signal: Some("Hangup".into()),
                },
            },
            ServerMessage::Sessions(vec![SessionInfo {
                session,
                cwd: None,
                foreground: foreground.clone(),
                running_ms: 7_200_000,
                quiet_ms: 5,
                attached: false,
            }]),
            ServerMessage::ProcessInfo {
                session,
                foreground,
                quiet_ms: 0,
            },
            ServerMessage::Problem {
                session: None,
                kind: ProblemKind::Invalid,
                message: "no".into(),
            },
        ]
    }

    #[test]
    fn every_message_survives_the_wire() {
        let mut bytes = Vec::new();
        for message in client_messages() {
            write_message(&mut bytes, &message).unwrap();
        }
        let mut reader = bytes.as_slice();
        for message in client_messages() {
            assert_eq!(read_message(&mut reader).unwrap(), Some(message));
        }
        let mut bytes = Vec::new();
        for message in server_messages() {
            write_message(&mut bytes, &message).unwrap();
        }
        let mut reader = bytes.as_slice();
        for message in server_messages() {
            assert_eq!(read_message(&mut reader).unwrap(), Some(message));
        }
    }

    /// Helpers of other versions are still running on servers. If this fails, the
    /// wire format has changed: raise `PROTOCOL_VERSION` and update the numbers here.
    #[test]
    fn the_wire_format_has_not_changed() {
        assert_eq!(PROTOCOL_VERSION, 1);
        assert_eq!(encoded(&client_messages()), (9, 199, 1_291_270_266));
        assert_eq!(encoded(&server_messages()), (9, 237, 3_851_825_456));
    }

    /// `Hello` must stay readable for ever, whatever the version says.
    #[test]
    fn hello_never_changes() {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &ClientMessage::Hello { protocol: 7 }).unwrap();
        assert_eq!(bytes, [2, 0, 0, 0, 0, 7]);
        let hello = ServerMessage::Hello {
            protocol: 7,
            version: "1".into(),
        };
        let mut bytes = Vec::new();
        write_message(&mut bytes, &hello).unwrap();
        assert_eq!(bytes, [4, 0, 0, 0, 0, 7, 1, b'1']);
    }

    /// Number of messages, bytes, and an FNV-1a checksum of them.
    fn encoded(messages: &[impl Serialize]) -> (usize, usize, u32) {
        let mut bytes = Vec::new();
        for message in messages {
            write_message(&mut bytes, message).unwrap();
        }
        let checksum = bytes.iter().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
        });
        (messages.len(), bytes.len(), checksum)
    }
}
