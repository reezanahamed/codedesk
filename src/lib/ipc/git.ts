import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'
import type { FolderRef, WatchId } from './types'

/** Rust command names for the `git` domain (src-tauri/src/commands/git.rs). */
export const GIT_COMMANDS = {
  status: 'git_status',
} as const

/** Event: a fresh git status for a watched folder (src-tauri/src/events.rs). */
export const GIT_STATUS_EVENT = 'git://status'

/** File mark (ui-spec §5.3; Rust: `core_git::Mark`). */
export type GitMark = 'M' | 'A' | 'D' | 'U'

/**
 * Git facts for one open folder (Rust: `core_git::GitStatus`). Paths are relative
 * to the folder; a key ending in `/` is a whole folder (untracked / ignored: all
 * of it counts).
 */
export interface GitStatus {
  repo: boolean
  /** Branch, or short commit id when detached; null outside a repo. */
  branch: string | null
  marks: Record<string, GitMark>
  ignored: string[]
  truncated: boolean
}

/** Payload of `git://status` (Rust: `GitStatusPayload`). */
export interface GitStatusChanged {
  watchId: WatchId
  status: GitStatus
}

/** Status of the open folder right now (first load, focus, Refresh). */
export function gitStatus(folder: FolderRef): Promise<GitStatus> {
  return call<GitStatus>(GIT_COMMANDS.status, { ...folder })
}

/** Listen for git status updates. Resolves to a function that stops listening. */
export function onGitStatus(handler: (change: GitStatusChanged) => void): Promise<() => void> {
  return guard(() => listen<GitStatusChanged>(GIT_STATUS_EVENT, (event) => handler(event.payload)))
}
