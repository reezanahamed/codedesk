import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  LAYOUT_SAVE_DEBOUNCE_MS,
  LAYOUT_STATE_KEY,
  SIDEBAR_WIDTH,
  VIEWER_WIDTH,
} from '../constants'
import { configGet, configSet } from '../ipc/config'
import { DEFAULT_LAYOUT, LayoutStore, parseLayout, viewerMaxWidth } from './layout.svelte'

vi.mock('../ipc/config', () => ({ configGet: vi.fn(), configSet: vi.fn() }))
const getMock = vi.mocked(configGet)
const setMock = vi.mocked(configSet)

describe('parseLayout', () => {
  it('uses defaults for missing or broken data', () => {
    expect(parseLayout(null)).toEqual(DEFAULT_LAYOUT)
    expect(parseLayout('junk')).toEqual(DEFAULT_LAYOUT)
    expect(parseLayout({ sidebarWidth: 'wide', activity: 'nope', viewerVisible: 1 })).toEqual(
      DEFAULT_LAYOUT,
    )
  })

  it('keeps valid fields and clamps widths', () => {
    const parsed = parseLayout({
      sidebarWidth: 9999,
      sidebarVisible: false,
      activity: 'ssh',
      viewerWidth: 10,
    })
    expect(parsed.sidebarWidth).toBe(SIDEBAR_WIDTH.max)
    expect(parsed.sidebarVisible).toBe(false)
    expect(parsed.activity).toBe('ssh')
    expect(parsed.viewerWidth).toBe(VIEWER_WIDTH.min)
  })
})

describe('viewerMaxWidth', () => {
  it('is 60% of the window, never below the minimum', () => {
    expect(viewerMaxWidth(1000)).toBe(600)
    expect(viewerMaxWidth(300)).toBe(VIEWER_WIDTH.min)
  })
})

describe('LayoutStore', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    getMock.mockReset()
    setMock.mockReset().mockResolvedValue()
  })
  afterEach(() => vi.useRealTimers())

  function store(windowWidth = 1280) {
    const s = new LayoutStore()
    s.windowWidth = windowWidth
    return s
  }

  it('toggles sidebar and viewer', () => {
    const s = store()
    s.toggleSidebar()
    expect(s.sidebarVisible).toBe(false)
    s.toggleViewer()
    expect(s.viewerVisible).toBe(false)
    s.showViewer()
    expect(s.viewerVisible).toBe(true)
  })

  it('clamps widths to their limits', () => {
    const s = store(1000)
    s.setSidebarWidth(10)
    expect(s.sidebarWidth).toBe(SIDEBAR_WIDTH.min)
    s.setSidebarWidth(10_000)
    expect(s.sidebarWidth).toBe(SIDEBAR_WIDTH.max)
    s.setViewerWidth(10_000)
    expect(s.viewerWidth).toBe(600)
  })

  it('shows a saved viewer width no wider than the current window allows', () => {
    const s = store(2000)
    s.setViewerWidth(1000)
    s.windowWidth = 1000
    expect(s.viewerWidth).toBe(1000)
    expect(s.viewerWidthShown).toBe(600)
  })

  it('choosing an activity opens the sidebar', () => {
    const s = store()
    s.toggleSidebar()
    s.setActivity('ssh')
    expect(s.activity).toBe('ssh')
    expect(s.sidebarVisible).toBe(true)
  })

  it('saves once after changes settle', () => {
    const s = store()
    s.setSidebarWidth(300)
    s.setSidebarWidth(310)
    s.toggleViewer()
    expect(setMock).not.toHaveBeenCalled()
    vi.advanceTimersByTime(LAYOUT_SAVE_DEBOUNCE_MS)
    expect(setMock).toHaveBeenCalledExactlyOnceWith(LAYOUT_STATE_KEY, {
      ...DEFAULT_LAYOUT,
      sidebarWidth: 310,
      viewerVisible: false,
    })
  })

  it('flush saves right away', () => {
    const s = store()
    s.toggleSidebar()
    s.flush()
    expect(setMock).toHaveBeenCalledOnce()
  })

  it('loads the saved layout (restored after restart)', async () => {
    getMock.mockResolvedValue({ ...DEFAULT_LAYOUT, sidebarWidth: 333, viewerVisible: false })
    const s = store()
    await s.load()
    expect(getMock).toHaveBeenCalledWith(LAYOUT_STATE_KEY)
    expect(s.sidebarWidth).toBe(333)
    expect(s.viewerVisible).toBe(false)
    vi.advanceTimersByTime(LAYOUT_SAVE_DEBOUNCE_MS)
    expect(setMock).not.toHaveBeenCalled()
  })

  it('reports the first save error in a row only', async () => {
    const error = { code: 'config_io', message: 'disk full' }
    setMock.mockRejectedValue(error)
    const s = store()
    const onSaveError = vi.fn()
    s.onSaveError = onSaveError
    s.toggleSidebar()
    s.flush()
    await vi.waitFor(() => expect(onSaveError).toHaveBeenCalledWith(error))
    s.toggleSidebar()
    s.flush()
    await vi.waitFor(() => expect(setMock).toHaveBeenCalledTimes(2))
    await Promise.resolve()
    expect(onSaveError).toHaveBeenCalledOnce()
  })
})
