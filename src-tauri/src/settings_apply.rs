//! Settings that Rust services use themselves (the window applies the rest).

use core_config::Settings;

use crate::state::AppState;

/// Hands the settings to the services. Call at start and after every change.
/// Reads no files itself; the next poll of each service uses the new values.
pub fn apply(state: &AppState, settings: &Settings) {
    state.usage.set_codex_enabled(settings.agents.codex_usage);
}
