import { call } from './invoke'
import type { HostId } from './types'

/** Rust command names for the `folders` domain (src-tauri/src/commands/folders.rs). */
export const FOLDERS_COMMANDS = {
  recent: 'folders_recent',
  open: 'folders_open',
  last: 'folders_last',
  setLast: 'folders_set_last',
  recentServers: 'folders_recent_servers',
  openServer: 'folders_open_server',
} as const

/** One recent folder on a server (Rust: `core_config::RecentServerFolder`). */
export interface RecentServerFolder {
  hostId: HostId
  /** Absolute, canonical path on the server. */
  path: string
  /** When a tab was last opened in it (Unix time, ms). */
  openedAt: number
}

/** One recent folder (Rust: `core_config::RecentFolder`). */
export interface RecentFolder {
  /** Absolute, canonical path. */
  path: string
  /** When a tab was last opened in it (Unix time, ms). */
  openedAt: number
}

/** Result of `foldersOpen` (Rust: `OpenedFolder`). */
export interface OpenedFolder {
  /** Canonical path: use this for the tab. */
  path: string
  /** Recent folders after the update, newest first. */
  recent: RecentFolder[]
}

/** Recent folders that still exist, newest first. */
export function foldersRecent(): Promise<RecentFolder[]> {
  return call<RecentFolder[]>(FOLDERS_COMMANDS.recent)
}

/**
 * A tab is opening in `path`: Rust checks it is a folder (error code
 * `config_not_a_folder` if not) and records it as recent + last folder.
 */
export function foldersOpen(path: string): Promise<OpenedFolder> {
  return call<OpenedFolder>(FOLDERS_COMMANDS.open, { path })
}

/** The folder to reopen at start, if it still exists. */
export function foldersLast(): Promise<string | null> {
  return call<string | null>(FOLDERS_COMMANDS.last)
}

/** The user switched to a tab in `path`. */
export function foldersSetLast(path: string): Promise<void> {
  return call<void>(FOLDERS_COMMANDS.setLast, { path })
}

/** Recent folders on all servers, newest first. */
export function foldersRecentServers(): Promise<RecentServerFolder[]> {
  return call<RecentServerFolder[]>(FOLDERS_COMMANDS.recentServers)
}

/** A server tab is opening in `path` (canonical) on `hostId`. Returns the new list. */
export function foldersOpenServer(hostId: HostId, path: string): Promise<RecentServerFolder[]> {
  return call<RecentServerFolder[]>(FOLDERS_COMMANDS.openServer, { hostId, path })
}
