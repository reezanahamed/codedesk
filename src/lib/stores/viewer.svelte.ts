import { SvelteMap } from 'svelte/reactivity'
import {
  fsReadFile,
  type FileContent,
  type FileVersion,
  type FsChanged,
  type ReadMode,
} from '../ipc/fs'
import { agentChangedBy } from '../ipc/agents'
import type { AppError, FolderRef } from '../ipc/types'
import { folderKey } from '../utils/folder-ref'
import { parentPath } from '../utils/paths'
import { files, type FilesStore } from './files.svelte'
import { layout, type LayoutStore } from './layout.svelte'

/** Place in a file (1-based), e.g. from `src/a.ts:12:5` in the terminal. */
export interface FilePosition {
  line: number
  column: number | null
}

/** The file one folder shows in the viewer. A new object per opened file. */
export class ViewedFile {
  /** The open folder the file is in (this computer or a server). */
  readonly folder: FolderRef
  /** Relative to the folder's root, `/`-separated. */
  readonly path: string
  /** null until the first answer. */
  content = $state.raw<FileContent | null>(null)
  version = $state.raw<FileVersion | null>(null)
  /** Agents that were working when the file was last changed (the app saw them). */
  changedBy = $state.raw<string[]>([])
  /** The last read failed (file deleted, no permission). */
  error = $state.raw<AppError | null>(null)
  /** Jump here as soon as text shows; the code view clears it. */
  goTo = $state.raw<FilePosition | null>(null)
  mode: ReadMode = 'whole'
  /** First visible line, so switching tabs keeps the scroll position. */
  topLine = 1
  /** Newest read request; older answers are ignored. */
  request = 0

  constructor(folder: FolderRef, path: string) {
    this.folder = folder
    this.path = path
  }
}

/**
 * What the viewer shows, per **folder** (like the file panel): tabs in the same
 * folder share it, and switching tabs brings back each folder's file.
 */
export class ViewerStore {
  readonly #viewed = new SvelteMap<string, ViewedFile>()
  readonly #files: Pick<FilesStore, 'setViewerDir'>
  readonly #layout: Pick<LayoutStore, 'showViewer'>

  constructor(
    filesStore: Pick<FilesStore, 'setViewerDir'>,
    layoutStore: Pick<LayoutStore, 'showViewer'>,
  ) {
    this.#files = filesStore
    this.#layout = layoutStore
  }

  /** The file shown for a folder. */
  file(folder: FolderRef | null | undefined): ViewedFile | null {
    return (folder && this.#viewed.get(folderKey(folder))) || null
  }

  /** Show `path` of the open folder, optionally at a line. */
  async open(folder: FolderRef, path: string, position: FilePosition | null = null): Promise<void> {
    this.#layout.showViewer()
    let file = this.file(folder)
    if (file?.path !== path) {
      file = new ViewedFile(folder, path)
      this.#viewed.set(folderKey(folder), file)
      this.#files.setViewerDir(folder, parentPath(path))
    }
    // Read first: the line may have been written a moment ago.
    await this.refresh(file)
    if (position) file.goTo = position
  }

  /** "Show first 5 MB" (mockup screen 10). */
  showFirstPart(file: ViewedFile): Promise<void> {
    file.mode = 'firstPart'
    file.version = null // Same version, but now different content: read it.
    return this.refresh(file)
  }

  /** Read the file again; nothing is sent or redrawn when it hasn't changed. */
  async refresh(file: ViewedFile): Promise<void> {
    const request = ++file.request
    try {
      const { version, content } = await fsReadFile(file.folder, file.path, file.mode, file.version)
      if (request !== file.request) return
      // Unchanged: keep the old version object too (a new one would reload images).
      if (content) {
        file.content = content
        file.version = version
        void this.#attribute(file, version)
      }
      if (file.error) {
        file.error = null
        this.#watch(file, true) // The folder may be a new one with the same name.
      }
    } catch (error) {
      if (request !== file.request) return
      file.error = error as AppError
      this.#watch(file, false)
    }
  }

  /** `fs://changed` for a folder: re-check the shown file if it may be affected. */
  applyFsChanged(folder: FolderRef, change: FsChanged): void {
    const file = this.file(folder)
    if (!file) return
    const parent = parentPath(file.path)
    const affected =
      change.rescan ||
      change.contentDirs.includes(parent) ||
      // Also folders above it: one of them may have been deleted or replaced.
      change.dirs.some((dir) => dir === '' || dir === parent || parent.startsWith(`${dir}/`))
    if (affected) void this.refresh(file)
  }

  /** Forget files of folders no tab shows any more. */
  sync(folders: Iterable<FolderRef>): void {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- short-lived local
    const wanted = new Set([...folders].map(folderKey))
    for (const key of this.#viewed.keys()) {
      if (!wanted.has(key)) this.#viewed.delete(key)
    }
  }

  /** "Changed by claude": ask for each new version of the file. */
  async #attribute(file: ViewedFile, version: FileVersion): Promise<void> {
    let agents: string[] = []
    try {
      agents = await agentChangedBy(file.folder, file.path, version.modifiedMs)
    } catch {
      // The file or folder is gone again; the viewer shows that itself.
    }
    if (file.version === version) file.changedBy = agents
  }

  #watch(file: ViewedFile, on: boolean): void {
    if (this.file(file.folder) !== file) return
    this.#files.setViewerDir(file.folder, on ? parentPath(file.path) : null)
  }
}

export const viewer = new ViewerStore(files, layout)
