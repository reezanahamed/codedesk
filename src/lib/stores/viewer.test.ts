import { beforeEach, describe, expect, it, vi } from 'vitest'
import { agentChangedBy } from '../ipc/agents'
import { fsReadFile, type FileRead } from '../ipc/fs'
import type { FolderRef, WatchId } from '../ipc/types'
import { ViewerStore } from './viewer.svelte'

vi.mock('../ipc/agents', () => ({ agentChangedBy: vi.fn() }))
vi.mock('../ipc/fs', () => ({ fsReadFile: vi.fn() }))

const here = (root: string): FolderRef => ({ location: { kind: 'local' }, root })
const SHOP = here('/home/me/shop')
const API = here('/home/me/api')
const read = vi.mocked(fsReadFile)
const answer = (text: string, modifiedMs = 1): FileRead => ({
  version: { size: text.length, modifiedMs },
  content: { kind: 'text', text, lossy: false, truncated: false },
})
const change = (part: { dirs?: string[]; contentDirs?: string[]; rescan?: boolean }) => ({
  watchId: 'w' as WatchId,
  dirs: [],
  contentDirs: [],
  rescan: false,
  watchError: null,
  ...part,
})

describe('ViewerStore', () => {
  const setViewerDir = vi.fn()
  const showViewer = vi.fn()
  let store: ViewerStore

  beforeEach(() => {
    vi.resetAllMocks()
    store = new ViewerStore({ setViewerDir }, { showViewer })
    read.mockResolvedValue(answer('one'))
    vi.mocked(agentChangedBy).mockResolvedValue([])
  })

  it('opens a file, shows the panel and watches its folder', async () => {
    await store.open(SHOP, 'src/a.ts')
    expect(store.file(SHOP)?.path).toBe('src/a.ts')
    expect(store.file(SHOP)?.content).toMatchObject({ text: 'one' })
    expect(read).toHaveBeenCalledWith(SHOP, 'src/a.ts', 'whole', null)
    expect(showViewer).toHaveBeenCalled()
    expect(setViewerDir).toHaveBeenCalledWith(SHOP, 'src')
  })

  it('remembers one file per folder until no tab uses the folder', async () => {
    await store.open(SHOP, 'a.ts')
    await store.open(API, 'main.go')
    expect(store.file(SHOP)?.path).toBe('a.ts')
    expect(store.file(API)?.path).toBe('main.go')
    expect(store.file(null)).toBeNull()
    store.sync([API])
    expect(store.file(SHOP)).toBeNull()
    expect(store.file(API)?.path).toBe('main.go')
  })

  it('opening the same file again keeps it and jumps to the line', async () => {
    await store.open(SHOP, 'a.ts')
    const file = store.file(SHOP)
    await store.open(SHOP, 'a.ts', { line: 12, column: 5 })
    expect(store.file(SHOP)).toBe(file)
    expect(file?.goTo).toEqual({ line: 12, column: 5 })
  })

  it('re-checks the file only for changes that can affect it', async () => {
    await store.open(SHOP, 'src/auth/a.ts')
    read.mockClear()
    store.applyFsChanged(SHOP, change({ contentDirs: ['src', ''] }))
    store.applyFsChanged(SHOP, change({ dirs: ['tests', 'src/authors'] }))
    store.applyFsChanged(API, change({ rescan: true }))
    expect(read).not.toHaveBeenCalled()
    store.applyFsChanged(SHOP, change({ contentDirs: ['src/auth'] }))
    store.applyFsChanged(SHOP, change({ dirs: ['src'] }))
    store.applyFsChanged(SHOP, change({ rescan: true }))
    expect(read).toHaveBeenCalledTimes(3)
    expect(read).toHaveBeenLastCalledWith(SHOP, 'src/auth/a.ts', 'whole', {
      size: 3,
      modifiedMs: 1,
    })
  })

  it('an unchanged file keeps its content and version objects (no reload)', async () => {
    await store.open(SHOP, 'a.ts')
    const file = store.file(SHOP)!
    const { content, version } = file
    read.mockResolvedValue({ version: { size: 3, modifiedMs: 1 }, content: null })
    await store.refresh(file)
    expect(file.content).toBe(content)
    expect(file.version).toBe(version)
  })

  it('"Show first 5 MB" reads again, and later reloads stay in that mode', async () => {
    read.mockResolvedValue({ version: { size: 9e6, modifiedMs: 1 }, content: { kind: 'tooLarge' } })
    await store.open(SHOP, 'big.json')
    const file = store.file(SHOP)!
    await store.showFirstPart(file)
    expect(read).toHaveBeenLastCalledWith(SHOP, 'big.json', 'firstPart', null)
    await store.refresh(file)
    expect(read.mock.lastCall?.[2]).toBe('firstPart')
  })

  it('asks who changed each new version of the file', async () => {
    vi.mocked(agentChangedBy).mockResolvedValueOnce(['claude'])
    await store.open(SHOP, 'a.ts')
    const file = store.file(SHOP)!
    await vi.waitFor(() => expect(file.changedBy).toEqual(['claude']))
    expect(agentChangedBy).toHaveBeenCalledExactlyOnceWith(SHOP, 'a.ts', 1)
    read.mockResolvedValue(answer('mine', 2))
    await store.refresh(file)
    await vi.waitFor(() => expect(file.changedBy).toEqual([]))
  })

  it('an older answer that arrives late is ignored', async () => {
    let finishOld: (value: FileRead) => void = () => {}
    read.mockReturnValueOnce(new Promise((resolve) => (finishOld = resolve)))
    const opening = store.open(SHOP, 'a.ts')
    const file = store.file(SHOP)!
    read.mockResolvedValueOnce(answer('new', 2))
    await store.refresh(file)
    finishOld(answer('old', 1))
    await opening
    expect(file.content).toMatchObject({ text: 'new' })
  })

  it('a deleted file reports the error and watches again when it is back', async () => {
    await store.open(SHOP, 'src/a.ts')
    const file = store.file(SHOP)!
    read.mockRejectedValueOnce({ code: 'fs_not_found', message: 'gone' })
    await store.refresh(file)
    expect(file.error?.code).toBe('fs_not_found')
    expect(setViewerDir).toHaveBeenLastCalledWith(SHOP, null)
    await store.refresh(file)
    expect(file.error).toBeNull()
    expect(setViewerDir).toHaveBeenLastCalledWith(SHOP, 'src')
  })
})
