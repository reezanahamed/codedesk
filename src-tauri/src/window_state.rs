//! The window comes back with its size, position and maximized state
//! (workflow 11, decision #214). `tauri-plugin-window-state` keeps them in
//! `.window-state.json` in the app config folder.

use tauri::Runtime;
use tauri::plugin::TauriPlugin;
use tauri_plugin_window_state::{Builder, StateFlags};

/// What comes back. Not the decorations (the app draws its own title bar) and
/// not visibility: the window always opens visible.
pub const RESTORED: StateFlags = StateFlags::SIZE
    .union(StateFlags::POSITION)
    .union(StateFlags::MAXIMIZED);

/// The plugin, saving and restoring [`RESTORED`].
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::default().with_state_flags(RESTORED).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_size_position_maximized_only() {
        assert!(RESTORED.contains(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED));
        for flag in [
            StateFlags::DECORATIONS,
            StateFlags::VISIBLE,
            StateFlags::FULLSCREEN,
        ] {
            assert!(!RESTORED.intersects(flag), "{flag:?}");
        }
    }
}
