import { LAST_FOLDER_SAVE_DEBOUNCE_MS, RECENT_FOLDERS_SHOWN } from '../constants'
import { appHomeDir } from '../ipc/app'
import {
  foldersLast,
  foldersOpen,
  foldersRecent,
  foldersSetLast,
  type RecentFolder,
} from '../ipc/folders'
import type { AppError } from '../ipc/types'
import { debounce } from '../utils/debounce'
import { displayPath } from '../utils/paths'

/**
 * Folders on this computer: the home folder (for `~/…` paths), recent folders
 * and the last folder (workflow 01: the next start reopens it). Data lives in
 * Rust (`core-config`), which also checks every path.
 */
export class FoldersStore {
  home = $state<string | null>(null)
  recent = $state<RecentFolder[]>([])
  /** The few recent folders lists show (+ menu, welcome, screen 11). */
  readonly recentShown = $derived(this.recent.slice(0, RECENT_FOLDERS_SHOWN))
  /** Saving the last folder failed (set by the app to show a toast). */
  onError: (title: string, error: AppError) => void = () => {}

  #saveLast = debounce((path: string) => {
    foldersSetLast(path).catch((error: AppError) =>
      this.onError("Couldn't remember the last folder", error),
    )
  }, LAST_FOLDER_SAVE_DEBOUNCE_MS)

  /** Home folder and recent folders (at start). */
  async load(): Promise<void> {
    const [home, recent] = await Promise.all([appHomeDir(), foldersRecent()])
    this.home = home
    this.recent = recent
  }

  /** A path for people: `~/projects/shop`. */
  display(path: string): string {
    return displayPath(path, this.home)
  }

  /**
   * A tab is opening in `path`. Rust checks it is a folder and records it.
   * Resolves to the canonical path to use for the tab.
   */
  async open(path: string): Promise<string> {
    const opened = await foldersOpen(path)
    this.recent = opened.recent
    return opened.path
  }

  /** The folder to reopen at start, if it still exists. */
  last(): Promise<string | null> {
    return foldersLast()
  }

  /** The user is now working in `path` (debounced: tab switching is fast). */
  rememberLast(path: string): void {
    this.#saveLast(path)
  }

  /** Save a pending "last folder" now (before the window closes). */
  flush(): void {
    this.#saveLast.flush()
  }
}

export const folders = new FoldersStore()
