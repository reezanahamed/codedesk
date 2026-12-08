import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { LAST_FOLDER_SAVE_DEBOUNCE_MS, RECENT_FOLDERS_SHOWN } from '../constants'
import { appHomeDir } from '../ipc/app'
import { foldersOpen, foldersRecent, foldersSetLast } from '../ipc/folders'
import { FoldersStore } from './folders.svelte'

vi.mock('../ipc/app', () => ({ appHomeDir: vi.fn() }))
vi.mock('../ipc/folders', () => ({
  foldersOpen: vi.fn(),
  foldersLast: vi.fn(),
  foldersRecent: vi.fn(),
  foldersSetLast: vi.fn(),
}))

const entries = (n: number) =>
  Array.from({ length: n }, (_, i) => ({ path: `/home/me/p${i}`, openedAt: i }))

describe('FoldersStore', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.mocked(foldersSetLast).mockReset().mockResolvedValue(undefined)
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('loads home + recent and shows paths with ~', async () => {
    vi.mocked(appHomeDir).mockResolvedValue('/home/me')
    vi.mocked(foldersRecent).mockResolvedValue(entries(8))
    const store = new FoldersStore()
    await store.load()
    expect(store.display('/home/me/p1')).toBe('~/p1')
    expect(store.recentShown).toHaveLength(RECENT_FOLDERS_SHOWN)
  })

  it('open takes the list Rust returns (Rust dedupes and caps)', async () => {
    vi.mocked(foldersOpen).mockResolvedValue({ path: '/home/me/p0', recent: entries(2) })
    const store = new FoldersStore()
    await expect(store.open('/home/me/p0/')).resolves.toBe('/home/me/p0')
    expect(store.recent).toEqual(entries(2))
  })

  it('rememberLast saves once after tab switching settles', async () => {
    const store = new FoldersStore()
    store.rememberLast('/a')
    store.rememberLast('/b')
    store.rememberLast('/c')
    expect(foldersSetLast).not.toHaveBeenCalled()
    vi.advanceTimersByTime(LAST_FOLDER_SAVE_DEBOUNCE_MS)
    expect(foldersSetLast).toHaveBeenCalledOnce()
    expect(foldersSetLast).toHaveBeenCalledWith('/c')
  })

  it('reports a failed save', async () => {
    vi.mocked(foldersSetLast).mockRejectedValue({ code: 'config_io', message: 'disk full' })
    const store = new FoldersStore()
    const onError = vi.fn()
    store.onError = onError
    store.rememberLast('/a')
    store.flush()
    await vi.waitFor(() => expect(onError).toHaveBeenCalled())
  })
})
