import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FILES_WATCH_DIRS_DEBOUNCE_MS } from '../constants'
import { fsListDir, fsUnwatch, fsWatch, fsWatchDirs, type DirListing } from '../ipc/fs'
import { gitStatus, type GitStatus } from '../ipc/git'
import type { ConnectionId, FolderRef, WatchId } from '../ipc/types'
import { FilesStore, type FolderView } from './files.svelte'

vi.mock('../ipc/fs', () => ({
  fsWatch: vi.fn(),
  fsWatchDirs: vi.fn(() => Promise.resolve()),
  fsUnwatch: vi.fn(() => Promise.resolve()),
  fsListDir: vi.fn(),
}))
vi.mock('../ipc/git', () => ({ gitStatus: vi.fn() }))

const here = (root: string): FolderRef => ({ location: { kind: 'local' }, root })
const SHOP = here('/home/me/shop')
const API = here('/home/me/api')
const TREE: Record<string, DirListing> = {
  '': {
    entries: [
      { name: 'src', kind: 'dir' },
      { name: 'a.ts', kind: 'file' },
    ],
  },
  src: { entries: [{ name: 'main.ts', kind: 'file' }] },
}
const STATUS: GitStatus = {
  repo: true,
  branch: 'main',
  marks: { 'a.ts': 'M' },
  ignored: [],
  truncated: false,
}

const watchIdOf = ({ location, root }: FolderRef) =>
  `watch:${location.kind === 'remote' ? location.connectionId : ''}:${root}` as WatchId
const settle = () => new Promise((resolve) => setTimeout(resolve))

async function openedView(store: FilesStore, root = SHOP, all = [root]): Promise<FolderView> {
  store.sync(all)
  await vi.waitFor(() => expect(store.view(root)?.listings.has('')).toBe(true))
  return store.view(root) as FolderView
}

describe('FilesStore', () => {
  let store: FilesStore

  beforeEach(() => {
    vi.clearAllMocks()
    store = new FilesStore()
    vi.mocked(fsWatch).mockImplementation(async (folder) => ({
      watchId: watchIdOf(folder),
      root: folder.root,
      watchError: null,
      listing: null,
    }))
    vi.mocked(fsListDir).mockImplementation(async (_root, path) => {
      const listing = TREE[path]
      if (!listing) throw { code: 'fs_not_found', message: 'gone' }
      return listing
    })
    vi.mocked(gitStatus).mockResolvedValue(STATUS)
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('opens one view per folder: watch, list root, git status', async () => {
    const view = await openedView(store)
    expect(fsWatch).toHaveBeenCalledWith(SHOP)
    expect(view.rows.map((row) => `${row.key}${row.mark ? ` ${row.mark}` : ''}`)).toEqual([
      'src',
      'a.ts M',
    ])
    expect(view.branch).toBe('main')
  })

  it("shows the root's entries from the watch's answer, without listing it again", async () => {
    vi.mocked(fsWatch).mockResolvedValue({
      watchId: watchIdOf(SHOP),
      root: SHOP.root,
      watchError: null,
      listing: TREE[''] ?? null,
    })
    const view = await openedView(store)
    expect(view.rows.map((row) => row.key)).toEqual(['src', 'a.ts'])
    expect(fsListDir).not.toHaveBeenCalled()
  })

  it('a folder without live updates is still listed, with one warning', async () => {
    const watchError = { code: 'fs_watch', message: 'inotify limit' }
    vi.mocked(fsWatch).mockResolvedValue({
      watchId: watchIdOf(SHOP),
      root: SHOP.root,
      watchError,
      listing: null,
    })
    vi.mocked(fsWatchDirs).mockRejectedValueOnce(watchError)
    store.onError = vi.fn()
    const view = await openedView(store)
    expect(view.error).toBeNull()
    vi.useFakeTimers()
    store.toggle(view, 'src')
    await vi.advanceTimersByTimeAsync(FILES_WATCH_DIRS_DEBOUNCE_MS)
    expect(fsWatchDirs).toHaveBeenCalled()
    expect(store.onError).toHaveBeenCalledExactlyOnceWith(expect.any(String), watchError)
  })

  it('sync shares one view per folder and closes unused ones', async () => {
    await openedView(store)
    store.sync([SHOP, SHOP, API])
    expect(fsWatch).toHaveBeenCalledTimes(2)
    await vi.waitFor(() => expect(store.view(API)?.watchId).toBe(watchIdOf(API)))
    store.sync([API])
    expect(store.view(SHOP)).toBeUndefined()
    expect(fsUnwatch).toHaveBeenCalledWith(watchIdOf(SHOP))
  })

  it('the same path on a server is another folder', async () => {
    const server: FolderRef = {
      location: { kind: 'remote', connectionId: 'c-1' as ConnectionId },
      root: SHOP.root,
    }
    store.sync([SHOP, server])
    await vi.waitFor(() => expect(store.view(server)?.watchId).toBe(watchIdOf(server)))
    expect(store.view(SHOP)).not.toBe(store.view(server))
    expect(fsWatch).toHaveBeenCalledWith(server)
    expect(store.folderOfWatch(watchIdOf(server))).toEqual(server)
    store.sync([server])
    expect(store.view(SHOP)).toBeUndefined()
    expect(store.view(server)).toBeDefined()
  })

  it('a folder closed before its watch started is unwatched right away', async () => {
    store.sync([SHOP])
    store.sync([])
    await settle()
    expect(fsUnwatch).toHaveBeenCalledWith(watchIdOf(SHOP))
    expect(fsListDir).not.toHaveBeenCalled()
  })

  it('toggle loads the folder and tells Rust which folders to watch (debounced)', async () => {
    const view = await openedView(store)
    vi.useFakeTimers()
    store.toggle(view, 'src')
    await vi.waitFor(() => expect(view.listings.has('src')).toBe(true))
    expect(view.rows.map((row) => row.key)).toEqual(['src', 'src/main.ts', 'a.ts'])
    expect(fsWatchDirs).not.toHaveBeenCalled()
    vi.advanceTimersByTime(FILES_WATCH_DIRS_DEBOUNCE_MS)
    expect(fsWatchDirs).toHaveBeenLastCalledWith(watchIdOf(SHOP), ['src'])

    store.toggle(view, 'src')
    expect(view.rows.map((row) => row.key)).toEqual(['src', 'a.ts'])
    vi.advanceTimersByTime(FILES_WATCH_DIRS_DEBOUNCE_MS)
    expect(fsWatchDirs).toHaveBeenLastCalledWith(watchIdOf(SHOP), [])
  })

  it('a folder that can no longer be watched is said once', async () => {
    const errors: string[] = []
    store.onError = (title) => errors.push(title)
    await openedView(store)
    const failed = { watchId: watchIdOf(SHOP), dirs: [], contentDirs: [], rescan: false }
    store.applyFsChanged({ ...failed, watchError: 'inotify limit' })
    store.applyFsChanged({ ...failed, watchError: 'inotify limit' })
    expect(errors).toEqual(['Some folders won’t update by themselves'])
  })

  it('folders expanded while the watch starts are watched once it is there', async () => {
    let started: () => void = () => {}
    vi.mocked(fsWatch).mockImplementationOnce(
      (folder) =>
        new Promise((resolve) => {
          started = () =>
            resolve({
              watchId: watchIdOf(folder),
              root: folder.root,
              watchError: null,
              listing: null,
            })
        }),
    )
    store.sync([SHOP])
    const view = store.view(SHOP) as FolderView
    store.toggle(view, 'src')
    await new Promise((resolve) => setTimeout(resolve, FILES_WATCH_DIRS_DEBOUNCE_MS + 50))
    expect(fsWatchDirs).not.toHaveBeenCalled()
    started()
    await vi.waitFor(() => expect(fsWatchDirs).toHaveBeenCalledWith(watchIdOf(SHOP), ['src']))
  })

  it('Refresh starts the watch again when the first one failed', async () => {
    vi.mocked(fsWatch).mockRejectedValueOnce({ code: 'ssh_offline', message: 'offline' })
    store.sync([SHOP])
    const view = store.view(SHOP) as FolderView
    await vi.waitFor(() => expect(view.error?.code).toBe('ssh_offline'))
    await store.refresh(view)
    expect(view.watchId).toBe(watchIdOf(SHOP))
    expect(view.error).toBeNull()
    expect(view.listings.has('')).toBe(true)
  })

  it('Refresh also watches the shown folders again', async () => {
    const view = await openedView(store)
    vi.mocked(fsWatchDirs).mockClear()
    await store.refresh(view)
    await vi.waitFor(() => expect(fsWatchDirs).toHaveBeenCalled())
  })

  it('fs://changed re-lists only shown folders; rescan re-lists all', async () => {
    const view = await openedView(store)
    vi.mocked(fsListDir).mockClear()
    store.applyFsChanged({
      watchId: watchIdOf(SHOP),
      dirs: ['', 'hidden'],
      contentDirs: [],
      rescan: false,
      watchError: null,
    })
    await settle()
    expect(fsListDir).toHaveBeenCalledTimes(1)
    expect(fsListDir).toHaveBeenCalledWith(SHOP, '')

    view.expanded.add('src')
    vi.mocked(fsListDir).mockClear()
    store.applyFsChanged({
      watchId: watchIdOf(SHOP),
      dirs: [],
      contentDirs: [],
      rescan: true,
      watchError: null,
    })
    await settle()
    expect(
      vi
        .mocked(fsListDir)
        .mock.calls.map((call) => call[1])
        .sort(),
    ).toEqual(['', 'src'])
  })

  it('git://status replaces the marks of the matching folder only', async () => {
    const view = await openedView(store)
    store.applyGitStatus({
      watchId: watchIdOf(SHOP),
      status: { ...STATUS, marks: { src: 'U' }, branch: 'feature' },
    })
    expect(view.branch).toBe('feature')
    expect(view.rows.find((row) => row.key === 'a.ts')?.mark).toBeNull()
    store.applyGitStatus({ watchId: 'other' as WatchId, status: STATUS })
    expect(view.branch).toBe('feature')
  })

  it('a late, older answer does not overwrite a newer one', async () => {
    const view = await openedView(store)
    let resolveOld: (listing: DirListing) => void = () => {}
    vi.mocked(fsListDir).mockImplementationOnce(
      () => new Promise((resolve) => (resolveOld = resolve)),
    )
    const old = store.loadDir(view, '')
    const fresh = { entries: [{ name: 'new.ts', kind: 'file' as const }] }
    vi.mocked(fsListDir).mockResolvedValueOnce(fresh)
    await store.loadDir(view, '')
    resolveOld({ entries: [] })
    await old
    expect(view.listings.get('')).toBe(fresh)
  })

  it('a subfolder that fails collapses and shows an error; a failing root shows in the view', async () => {
    const onError = vi.fn()
    store.onError = onError
    const view = await openedView(store)
    store.toggle(view, 'gone')
    await settle()
    expect(view.expanded.has('gone')).toBe(false)
    expect(onError).toHaveBeenCalledWith(
      "Couldn't open gone",
      expect.objectContaining({ code: 'fs_not_found' }),
    )

    vi.mocked(fsListDir).mockRejectedValueOnce({ code: 'fs_not_found', message: 'gone' })
    await store.loadDir(view, '')
    expect(view.error?.code).toBe('fs_not_found')
  })

  it('refresh forgets hidden listings and reloads shown ones + git', async () => {
    const view = await openedView(store)
    store.toggle(view, 'src')
    await vi.waitFor(() => expect(view.listings.has('src')).toBe(true))
    store.toggle(view, 'src')
    vi.mocked(fsListDir).mockClear()
    vi.mocked(gitStatus).mockClear()
    await store.refresh(view)
    expect(view.listings.has('src')).toBe(false)
    expect(fsListDir).toHaveBeenCalledTimes(1)
    expect(gitStatus).toHaveBeenCalledWith(SHOP)
  })

  it('collapse all clears expanded folders; selection and scroll stay per folder', async () => {
    const shop = await openedView(store)
    const api = await openedView(store, API, [SHOP, API])
    shop.selected = 'a.ts'
    shop.scrollTop = 120
    shop.expanded.add('src')
    store.collapseAll(shop)
    expect(shop.expanded.size).toBe(0)
    expect(api.selected).toBeNull()
    expect(store.view(SHOP)?.scrollTop).toBe(120)
  })

  it('a watch error is shown once per folder', async () => {
    const onError = vi.fn()
    store.onError = onError
    const view = await openedView(store)
    vi.mocked(fsWatchDirs).mockRejectedValue({ code: 'fs_watch', message: 'limit' })
    vi.useFakeTimers()
    store.toggle(view, 'src')
    vi.advanceTimersByTime(FILES_WATCH_DIRS_DEBOUNCE_MS)
    store.toggle(view, 'src')
    vi.advanceTimersByTime(FILES_WATCH_DIRS_DEBOUNCE_MS)
    vi.useRealTimers()
    await settle()
    expect(onError).toHaveBeenCalledTimes(1)
  })
})
