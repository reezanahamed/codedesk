//! What the app and `aterm-helper` say to each other (tech-spec §6).
//!
//! After connecting, the helper sends [`MAGIC`], then both sides send [`frame`]s. The
//! first one is always `Hello`. Output is counted: every byte of a session has a
//! number (`seq`), so an app that comes back continues exactly where it stopped.
//!
//! The types here are only for the wire and are not shared with other crates, because
//! a change is a change of the protocol: raise [`PROTOCOL_VERSION`].

pub mod error;
pub mod frame;
pub mod message;

pub use error::ProtoError;
pub use frame::{MAGIC, read_message, skip_to_magic, write_message};
pub use message::{
    AttachFrom, ClientMessage, Foreground, ProblemKind, ProgramExit, ServerMessage, SessionInfo,
    SpawnRequest, TerminalSize,
};

/// Raise it when an existing message changes. New messages go at the end of their enum
/// and also need a new number, because an old helper can't read them.
///
/// Each version has its own daemon, so a new app never breaks running sessions.
pub const PROTOCOL_VERSION: u32 = 1;
