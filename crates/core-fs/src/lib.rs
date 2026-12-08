//! File system for the file panel (Phase 04) and viewer (Phase 05):
//! the [`FileSystem`] trait, [`LocalFs`], path validation, a folder watcher
//! and a polling watch for servers ([`PollWatch`]).
//!
//! Every path coming from the UI goes through [`FileSystem::resolve`] first
//! (tech-spec §7). Nothing here depends on Tauri.

mod batch;
mod content;
mod entry;
mod error;
mod fs;
mod paths;
mod poll;
mod sort;
mod watch;

pub use batch::{ChangeBatcher, FsChange};
pub use content::{
    FileContent, FileRead, FileVersion, ReadMode, image_mime, read_content, read_up_to,
};
pub use entry::{
    DirListing, EntryKind, FsEntry, HIDDEN_NAMES, collect_listing, name_text, sort_entries,
};
pub use error::FsError;
pub use fs::{FileSystem, FsStat, LocalFs};
pub use paths::{canonical_root, join_relative, relative_text, resolve_inside, tidy_path};
pub use poll::{DirScanner, DirSnapshot, EntryStamp, PollTiming, PollWatch};
pub use sort::{NaturalKey, natural_cmp};
pub use watch::{ChangeCallback, DirWatch, LocalWatch};
