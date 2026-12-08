//! Terminal sessions: the [`PtyBackend`] trait, [`LocalPty`] (this computer),
//! the [`SessionManager`], output batching, flow control and the foreground
//! program of each session ([`ForegroundMonitor`]).
//!
//! No Tauri here: the app wires the callbacks to IPC channels and events.

pub mod backend;
pub mod batcher;
mod closing;
pub mod env;
pub mod error;
pub mod flow;
pub mod foreground;
mod interpreters;
pub mod local;
pub mod manager;
pub mod monitor;
mod processes;
mod session_threads;
mod terminal_io;
pub mod types;

pub use backend::{ExitSink, OutputSink, PtyBackend, PtySession, SessionCallbacks};
pub use batcher::OutputBatcher;
pub use error::PtyError;
pub use flow::FlowControl;
pub use foreground::ForegroundProcess;
pub use local::LocalPty;
pub use manager::{SessionExitSink, SessionManager};
pub use monitor::{ForegroundMonitor, ForegroundSink};
pub use session_threads::{Event, UNKNOWN_EXIT_CODE, pump};
pub use types::{ExitInfo, PtySize, SpawnOptions, binary_string_to_bytes};
