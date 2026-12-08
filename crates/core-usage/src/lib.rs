//! Usage limits of Claude Code and Codex on this computer.
//!
//! - **Claude** ([`claude_bridge`]): Claude Code hands its limits to its status line
//!   command. With the user's permission that command becomes a small script
//!   (`statusline.sh`) that saves the limits and then runs the user's own command.
//! - **Codex** ([`codex`]): the newest limits in Codex's own session files.
//!
//! [`UsageService`] looks at both and reports changes.
//!
//! [`SessionInfoService`] does the same for model, effort and context size of the
//! agents that run in the terminals; [`claude_context`] reads claude's full list.

pub mod claude_bridge;
pub mod claude_context;
pub mod claude_limits;
pub mod claude_session;
pub mod claude_settings;
pub mod codex;
pub mod codex_session;
pub mod codex_turn;
pub mod error;
pub mod model;
pub mod service;
pub mod session_info;

pub use claude_bridge::ClaudeBridge;
pub use claude_context::{ContextKind, ContextList, ContextRow};
pub use codex::CodexUsage;
pub use codex_turn::CodexReport;
pub use error::UsageError;
pub use model::{AgentUsage, UsageWindow};
pub use service::UsageService;
pub use session_info::{SessionDetails, SessionInfo, SessionInfoService, Terminal};
