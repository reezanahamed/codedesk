//! Shared building blocks used by every `core-*` crate and by the Tauri app.
//!
//! Nothing here depends on Tauri, so it can be unit-tested on its own.

pub mod error;
pub mod files;
pub mod ids;
pub mod limits;
pub mod location;
pub mod process;
pub mod text;
pub mod ticker;
pub mod time;

pub use error::{CommonError, ErrorCode};
pub use files::{create_private_dir, make_private_dir, write_atomic};
pub use ids::{ConnectionId, HostId, SessionId, TabId, WatchId};
pub use location::Location;
pub use process::{ProcessError, ProcessOutput, run_limited};
pub use ticker::Ticker;
pub use time::unix_ms;
