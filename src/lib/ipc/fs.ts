import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'
import type { AppError, FolderRef, WatchId } from './types'

/**
 * File panel folders and viewer files (src-tauri/src/commands/fs.rs). A folder
 * (location + root) is opened with `fsWatch`; every other call names that folder +
 * a path relative to it (`/`-separated, `''` = the root). Rust validates both
 * (tech-spec §7), a server path on the server.
 */

/** Rust command names for the `fs` domain. */
export const FS_COMMANDS = {
  watch: 'fs_watch',
  watchDirs: 'fs_watch_dirs',
  unwatch: 'fs_unwatch',
  listDir: 'fs_list_dir',
  reveal: 'fs_reveal',
  readFile: 'fs_read_file',
  readImage: 'fs_read_image',
  openExternal: 'fs_open_external',
  findFiles: 'fs_find_files',
} as const

/** Event: folders in a watched root changed (src-tauri/src/events.rs). */
export const FS_CHANGED_EVENT = 'fs://changed'

/** Rust: `core_fs::EntryKind`. `other` = broken link, link leaving the folder, socket… */
export type EntryKind = 'dir' | 'file' | 'other'

/** One folder entry (Rust: `core_fs::FsEntry`). */
export interface FsEntry {
  name: string
  kind: EntryKind
  /** Present (true) only for symbolic links. */
  symlink?: boolean
}

/** A folder's entries, folders first, natural order (Rust: `core_fs::DirListing`). */
export interface DirListing {
  entries: FsEntry[]
  /** Present (true) when the folder had too many entries and the rest was left out. */
  truncated?: boolean
}

/** Result of `fsWatch` (Rust: `WatchStarted`). */
export interface OpenedWatch {
  watchId: WatchId
  /** Canonical root path. */
  root: string
  /** Live updates don't work (e.g. the inotify limit); the folder can still be used. */
  watchError: AppError | null
  /** The root's entries, in the same answer; null if they couldn't be read (list again). */
  listing: DirListing | null
}

/** Payload of `fs://changed` (Rust: `FsChangedPayload`). */
export interface FsChanged {
  watchId: WatchId
  /** Changed folders relative to the root (`''` = root). */
  dirs: string[]
  /** Folders with a file whose content was written (same format). */
  contentDirs: string[]
  /** Events were lost: re-list every shown folder. */
  rescan: boolean
  /** Watching some folder failed: it won't update by itself (each failure once). */
  watchError: string | null
}

/** Cheap "did it change?" check (Rust: `core_fs::FileVersion`). */
export interface FileVersion {
  size: number
  modifiedMs: number
}

/** `firstPart` = cut a too-large text file at 5 MB (Rust: `core_fs::ReadMode`). */
export type ReadMode = 'whole' | 'firstPart'

/** A file's content for the viewer (Rust: `core_fs::FileContent`). */
export type FileContent =
  | {
      kind: 'text'
      text: string
      /** Some bytes weren't valid UTF-8 and show as `�`. */
      lossy: boolean
      /** Only the first part (the file is above the limit). */
      truncated: boolean
    }
  | { kind: 'image'; mime: string }
  | { kind: 'binary' }
  | { kind: 'tooLarge' }

/** Result of `fsReadFile` (Rust: `core_fs::FileRead`). */
export interface FileRead {
  version: FileVersion
  /** null = the file still has the `known` version. */
  content: FileContent | null
}

/** Open a folder for the panel: watch it and keep its git status fresh. */
export function fsWatch(folder: FolderRef): Promise<OpenedWatch> {
  return call<OpenedWatch>(FS_COMMANDS.watch, { ...folder })
}

/** The expanded folders (relative to the root); they are watched too. */
export function fsWatchDirs(watchId: WatchId, dirs: string[]): Promise<void> {
  return call<void>(FS_COMMANDS.watchDirs, { watchId, dirs })
}

/** Stop watching (no tab shows the folder any more). */
export function fsUnwatch(watchId: WatchId): Promise<void> {
  return call<void>(FS_COMMANDS.unwatch, { watchId })
}

/** Entries of `path` inside the open folder. */
export function fsListDir(folder: FolderRef, path: string): Promise<DirListing> {
  return call<DirListing>(FS_COMMANDS.listDir, { ...folder, path })
}

/** Show `path` in the system file manager (this computer only: `fs_not_local`). */
export function fsReveal(folder: FolderRef, path: string): Promise<void> {
  return call<void>(FS_COMMANDS.reveal, { ...folder, path })
}

/** Content of `path`. `known` = the version already shown, if any. */
export function fsReadFile(
  folder: FolderRef,
  path: string,
  mode: ReadMode,
  known: FileVersion | null,
): Promise<FileRead> {
  return call<FileRead>(FS_COMMANDS.readFile, { ...folder, path, mode, known })
}

/** Raw bytes of the image `path`. */
export function fsReadImage(folder: FolderRef, path: string): Promise<ArrayBuffer> {
  return call<ArrayBuffer>(FS_COMMANDS.readImage, { ...folder, path })
}

/** Open `path` with the system's default app (this computer only: `fs_not_local`). */
export function fsOpenExternal(folder: FolderRef, path: string): Promise<void> {
  return call<void>(FS_COMMANDS.openExternal, { ...folder, path })
}

/**
 * Which printed paths (relative, or absolute inside the root) are files in the
 * open folder: their relative path, or null. Same order as `paths`.
 */
export function fsFindFiles(folder: FolderRef, paths: string[]): Promise<(string | null)[]> {
  return call<(string | null)[]>(FS_COMMANDS.findFiles, { ...folder, paths })
}

/** Listen for changed folders. Resolves to a function that stops listening. */
export function onFsChanged(handler: (change: FsChanged) => void): Promise<() => void> {
  return guard(() => listen<FsChanged>(FS_CHANGED_EVENT, (event) => handler(event.payload)))
}
