//! What the usage panel shows.

use serde::Serialize;

/// Length of the 5-hour window.
pub const FIVE_HOURS_MINUTES: u32 = 5 * 60;
/// Length of the weekly window.
pub const WEEK_MINUTES: u32 = 7 * 24 * 60;

/// One limit, e.g. "72% of 5 hours used".
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    /// Length of the window: 300 = 5 hours, 10080 = a week.
    pub minutes: u32,
    /// How much is used (0–100; can be a bit above).
    pub used_percent: f64,
    /// When it starts again (Unix ms).
    pub resets_at_ms: Option<u64>,
}

/// The limits of one agent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage {
    /// Agent id (`claude`, `codex`).
    pub agent: &'static str,
    /// The app can read its limits (Claude needs the user's permission first).
    pub connected: bool,
    /// The app may also read model, effort and context size. `false` while
    /// `connected`: the user said yes before v0.4.1 and must be asked again.
    pub session_info: bool,
    /// Shortest first. Empty = nothing known yet.
    pub windows: Vec<UsageWindow>,
    /// When the agent last reported (Unix ms).
    pub updated_at_ms: Option<u64>,
}
