//! Settings, layout and session state with schema versions and migrations.
//!
//! Phase 01: `StateStore` — a JSON key/value file (`state.json`) used for the
//! layout (panel sizes and open/closed state). Phase 03: `FolderHistory` —
//! recent folders and the last folder. Phase 11: `SettingsStore` —
//! `settings.json` with a schema version and migrations.

pub mod error;
pub mod folders;
pub mod helper_hosts;
pub mod server_folders;
pub mod settings;
pub mod store;

pub use error::ConfigError;
pub use folders::{FolderHistory, RecentFolder};
pub use helper_hosts::{HelperHost, HelperHosts};
pub use server_folders::{RecentServerFolder, ServerFolderHistory};
pub use settings::{HelperPolicy, Settings, SettingsSnapshot, SettingsStore};
pub use store::StateStore;
