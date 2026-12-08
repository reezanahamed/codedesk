//! Errors of the agent setup.

use core_common::{ErrorCode, ProcessError};
use thiserror::Error;

/// Checking or installing an agent failed.
#[derive(Debug, Error)]
pub enum AgentError {
    /// No agent with this id that the app can install.
    #[error("unknown agent: {0:?}")]
    UnknownAgent(String),

    /// The shell that looks for installed agents failed.
    #[error("couldn't check which agents are installed: {0}")]
    Check(#[from] ProcessError),

    /// The shell ran but gave no answer (broken startup file, unusual shell).
    #[error("couldn't check which agents are installed: the shell gave no answer{}", detail(.0))]
    NoAnswer(String),
}

fn detail(line: &str) -> String {
    if line.is_empty() {
        String::new()
    } else {
        format!(" ({line})")
    }
}

impl ErrorCode for AgentError {
    fn code(&self) -> &'static str {
        match self {
            Self::UnknownAgent(_) => "agent_unknown",
            Self::Check(_) => "agent_check_failed",
            Self::NoAnswer(_) => "agent_check_no_answer",
        }
    }
}
