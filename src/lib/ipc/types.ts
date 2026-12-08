/**
 * Types shared with the Rust side. Hand-written (decision #59: tauri-specta is still
 * a release candidate). Every type here must match its Rust twin exactly — JSON
 * field names are camelCase on both sides.
 */

/** A UUID string that only accepts values of one kind (Rust: `core_common::ids`). */
type Id<Kind extends string> = string & { readonly __idKind: Kind }

export type SessionId = Id<'SessionId'>
export type ConnectionId = Id<'ConnectionId'>
export type HostId = Id<'HostId'>
export type TabId = Id<'TabId'>
export type WatchId = Id<'WatchId'>

/** Where a tab, folder or file lives (Rust: `core_common::Location`). */
export type Location = { kind: 'local' } | { kind: 'remote'; connectionId: ConnectionId }

/** An open folder: where it is and its absolute path there (every `fs_*` / `git_*` call). */
export interface FolderRef {
  location: Location
  root: string
}

/** Error returned by every Tauri command (Rust: `src-tauri/src/error.rs`). */
export interface AppError {
  code: string
  message: string
}
