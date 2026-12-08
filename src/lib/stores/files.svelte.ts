import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { FILES_WATCH_DIRS_DEBOUNCE_MS } from '../constants'
import {
  fsListDir,
  fsUnwatch,
  fsWatch,
  fsWatchDirs,
  type DirListing,
  type FsChanged,
} from '../ipc/fs'
import { gitStatus, type GitStatus, type GitStatusChanged } from '../ipc/git'
import type { AppError, FolderRef, WatchId } from '../ipc/types'
import { debounce, type Debounced } from '../utils/debounce'
import { folderKey } from '../utils/folder-ref'
import { buildRows, indexGit } from './file-tree'

/**
 * Page mark when a folder's own entries arrive: `pnpm perf` times the file panel
 * from here (tech-spec §8, decision #235). Mirrored in `e2e/perf/budgets.perf.ts`.
 */
export const ROOT_LISTED_MARK = 'files:root-listed'

/** The root's entries are shown from now on. */
function setRootListing(view: FolderView, listing: DirListing): void {
  // Only the last one: every change in a folder lists it again, for days.
  performance.clearMarks(ROOT_LISTED_MARK)
  performance.mark(ROOT_LISTED_MARK)
  view.listings.set('', listing)
  view.error = null
}

/**
 * File panel state per **folder** (not per tab): tabs in the same folder share
 * one view and one watch (workflow 02 step 6), and switching tabs keeps each
 * folder's expanded folders, selection and scroll (step 4). A folder is a
 * location + path: this computer or a server, the same code for both.
 */
export class FolderView {
  readonly folder: FolderRef
  readonly key: string
  watchId: WatchId | null = null
  /** Loaded folder listings by relative path (`''` = root). Values are never mutated. */
  readonly listings = new SvelteMap<string, DirListing>()
  readonly expanded = new SvelteSet<string>()
  selected = $state<string | null>(null)
  scrollTop = $state(0)
  git = $state.raw<GitStatus | null>(null)
  /** The root itself couldn't be listed (deleted, no permission). */
  error = $state.raw<AppError | null>(null)
  /** Folder of the file in the viewer: watched even when it isn't expanded. */
  viewerDir: string | null = null
  /** Closed (no tab uses the folder any more); late answers are dropped. */
  disposed = false
  /** Watching some folders failed once (inotify limit); told the user already. */
  watchWarned = false

  readonly gitIndex = $derived(indexGit(this.git))
  readonly rows = $derived(buildRows(this.listings, this.expanded, this.gitIndex))
  readonly branch = $derived(this.git?.repo ? this.git.branch : null)

  /** Newest request per folder: an older answer arriving late is ignored. */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- bookkeeping, not shown
  readonly requests = new Map<string, number>()
  syncWatch: Debounced<[]> | null = null

  constructor(folder: FolderRef) {
    this.folder = folder
    this.key = folderKey(folder)
  }

  /** Absolute path of the folder (at its location). */
  get root(): string {
    return this.folder.root
  }

  /** Folders whose listing is shown: the root and expanded ones. */
  shownDirs(): string[] {
    return ['', ...this.expanded]
  }
}

export class FilesStore {
  readonly views = new SvelteMap<string, FolderView>()
  /** Errors for the toast helper (set by the app). */
  onError: (title: string, error: AppError) => void = () => {}

  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- lookup only, not shown
  #byWatch = new Map<WatchId, FolderView>()
  #requestSeq = 0

  view(folder: FolderRef | null | undefined): FolderView | undefined {
    return folder ? this.views.get(folderKey(folder)) : undefined
  }

  /** The open folder a watch belongs to. */
  folderOfWatch(watchId: WatchId): FolderRef | undefined {
    return this.#byWatch.get(watchId)?.folder
  }

  /** The viewer shows a file from `dir` of `folder`; null = stop watching for it. */
  setViewerDir(folder: FolderRef, dir: string | null): void {
    const view = this.view(folder)
    if (!view || view.viewerDir === dir) return
    view.viewerDir = dir
    view.syncWatch?.()
  }

  /** Keep one view per folder that a tab shows: open new ones, close unused ones. */
  sync(folders: Iterable<FolderRef>): void {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- short-lived local
    const wanted = new Map([...folders].map((folder) => [folderKey(folder), folder]))
    for (const [key, folder] of wanted) {
      if (!this.views.has(key)) this.#open(folder)
    }
    for (const [key, view] of this.views) {
      if (!wanted.has(key)) this.#close(view)
    }
  }

  #open(folder: FolderRef): void {
    const view = new FolderView(folder)
    view.syncWatch = debounce(() => this.#syncWatchDirs(view), FILES_WATCH_DIRS_DEBOUNCE_MS)
    this.views.set(view.key, view)
    void (async () => {
      const error = await this.#watch(view)
      if (error) view.error = error
      if (error || view.disposed) return
      // The watch's answer has the root's entries, unless they couldn't be read.
      const listed = view.listings.has('') ? Promise.resolve() : this.loadDir(view, '')
      await Promise.all([listed, this.refreshGit(view)])
    })()
  }

  /** Starts the folder's live updates (and shows its entries); resolves to why it couldn't. */
  async #watch(view: FolderView): Promise<AppError | null> {
    try {
      const opened = await fsWatch(view.folder)
      if (view.disposed) {
        await fsUnwatch(opened.watchId)
        return null
      }
      view.watchId = opened.watchId
      this.#byWatch.set(opened.watchId, view)
      if (opened.listing) setRootListing(view, opened.listing)
      if (opened.watchError) this.#warnWatch(view, opened.watchError)
      // Folders expanded while it started (a slow server), the viewer's folder.
      if (view.expanded.size > 0 || view.viewerDir !== null) view.syncWatch?.()
      return null
    } catch (error) {
      return error as AppError
    }
  }

  #close(view: FolderView): void {
    view.disposed = true
    view.syncWatch?.cancel()
    this.views.delete(view.key)
    if (view.watchId) {
      this.#byWatch.delete(view.watchId)
      fsUnwatch(view.watchId).catch(() => {
        // Already gone on the Rust side; nothing to do.
      })
    }
  }

  /** (Re)load one folder's listing. A failing subfolder collapses with a toast. */
  async loadDir(view: FolderView, dir: string): Promise<void> {
    const request = ++this.#requestSeq
    view.requests.set(dir, request)
    try {
      const listing = await fsListDir(view.folder, dir)
      if (view.disposed || view.requests.get(dir) !== request) return
      if (dir === '') setRootListing(view, listing)
      else view.listings.set(dir, listing)
    } catch (error) {
      if (view.disposed || view.requests.get(dir) !== request) return
      view.listings.delete(dir)
      if (dir === '') {
        view.error = error as AppError
      } else if (view.expanded.delete(dir)) {
        view.syncWatch?.()
        this.onError(`Couldn't open ${dir}`, error as AppError)
      }
    }
  }

  async refreshGit(view: FolderView): Promise<void> {
    try {
      const status = await gitStatus(view.folder)
      if (!view.disposed) view.git = status
    } catch {
      // No marks is fine: git is optional and Rust logged why.
    }
  }

  /** Expand or collapse a folder. Expanding always re-reads it (cached rows show meanwhile). */
  toggle(view: FolderView, dir: string): void {
    if (view.expanded.delete(dir)) {
      view.syncWatch?.()
      return
    }
    view.expanded.add(dir)
    view.syncWatch?.()
    void this.loadDir(view, dir)
  }

  collapseAll(view: FolderView): void {
    view.expanded.clear()
    view.syncWatch?.()
  }

  /** Refresh button: re-read every shown folder and git; forget hidden listings. Also
   * watch them again (a folder that was deleted and came back). */
  async refresh(view: FolderView): Promise<void> {
    if (view.watchId === null) {
      // The first try failed (offline, the folder was gone).
      const error = await this.#watch(view)
      if (error) {
        view.error = error
        return
      }
    }
    view.syncWatch?.()
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- short-lived local
    const shown = new Set(view.shownDirs())
    for (const dir of view.listings.keys()) {
      if (!shown.has(dir)) view.listings.delete(dir)
    }
    await Promise.all([...[...shown].map((dir) => this.loadDir(view, dir)), this.refreshGit(view)])
  }

  /** `fs://changed`: re-read the changed folders that are on screen. */
  applyFsChanged(change: FsChanged): void {
    const view = this.#byWatch.get(change.watchId)
    if (!view) return
    if (change.watchError) this.#warnWatch(view, { code: 'fs_watch', message: change.watchError })
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- short-lived local
    const shown = new Set(view.shownDirs())
    const dirs = change.rescan ? [...shown] : change.dirs.filter((dir) => shown.has(dir))
    for (const dir of dirs) void this.loadDir(view, dir)
  }

  /** `git://status`. */
  applyGitStatus(change: GitStatusChanged): void {
    const view = this.#byWatch.get(change.watchId)
    if (view) view.git = change.status
  }

  #syncWatchDirs(view: FolderView): void {
    if (!view.watchId || view.disposed) return
    const dirs = [...view.expanded]
    if (view.viewerDir !== null && !view.expanded.has(view.viewerDir)) dirs.push(view.viewerDir)
    fsWatchDirs(view.watchId, dirs).catch((error: AppError) => this.#warnWatch(view, error))
  }

  /** Once per folder. */
  #warnWatch(view: FolderView, error: AppError): void {
    if (view.watchWarned) return
    view.watchWarned = true
    this.onError('Some folders won’t update by themselves', error)
  }
}

export const files = new FilesStore()
