//! AI agents in terminals: which ones we know ([`registry`]), what they are doing
//! ([`AgentService`]), which files they changed ([`ActivityLog`]), and how to
//! install them ([`installed`], [`setup`]).
//!
//! Where the state comes from, best source first:
//! 1. **OSC 7501** (Program Status Protocol, [`status`]) — Claude Code and Codex
//!    report `working` / `blocked` / `done` themselves.
//! 2. The **window title** (Gemini CLI, older versions).
//! 3. **OSC 9 / OSC 777** notifications and the **bell**.
//! 4. **Output activity** (any other agent).

pub mod activity;
pub mod error;
pub mod fallback;
pub mod installed;
pub mod not_found;
pub mod registry;
pub mod service;
pub mod session;
pub mod setup;
pub mod status;

pub use activity::ActivityLog;
pub use error::AgentError;
pub use installed::{AgentInfo, check_installed};
pub use service::{AgentEvent, AgentService};
pub use session::{AgentSignal, AgentStatus, Moment};
pub use setup::{SetupAction, setup_script};

use serde::{Deserialize, Serialize};

/// What an agent in a tab is doing (ui-spec §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentState {
    /// Plain shell, no agent.
    Shell,
    /// An agent is open and has not been given work yet.
    Idle,
    /// The agent works.
    Working,
    /// The agent waits for the user (a permission, a question, a login).
    Needs,
    /// The agent finished its work.
    Done,
    /// The agent stopped with an error.
    Error,
}

/// What an agent needs from the user (OSC 7501 `kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NeedKind {
    /// Approve something.
    Permission,
    /// Type an answer.
    Question,
    /// Log in.
    Auth,
}
