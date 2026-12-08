import { afterEach, describe, expect, it, vi } from 'vitest'
import { UPDATE_CHECK_INTERVAL_MS, UPDATE_FIRST_CHECK_DELAY_MS } from '../constants'
import type { UpdateReady } from '../ipc/update'
import { CloseAppStore } from './close-app.svelte'
import { tabLabel, TabsStore } from './tabs.svelte'
import { ToastStore } from './toasts.svelte'
import { UPDATE_DETAIL, UpdateStore, updateTitle } from './updates.svelte'

const READY: UpdateReady = { version: '1.0.0', notes: null }

function setup(check: () => Promise<UpdateReady | null> = () => Promise.resolve(READY)) {
  const toasts = new ToastStore()
  const tabs = new TabsStore()
  const closeApp = new CloseAppStore(tabs, (tab) => tabLabel(tab, null), vi.fn())
  const checkMock = vi.fn(check)
  const install = vi.fn(() => Promise.resolve())
  const store = new UpdateStore(toasts, closeApp, checkMock, install)
  const action = (label: string) => toasts.items[0]?.actions.find((a) => a.label === label)
  return { toasts, closeApp, store, check: checkMock, install, action }
}

afterEach(() => vi.useRealTimers())

describe('UpdateStore', () => {
  it('offers a downloaded version: Later closes the popup', async () => {
    const { store, toasts, action, install } = setup()
    await store.check()
    expect(toasts.items).toMatchObject([
      { kind: 'update', title: updateTitle('1.0.0'), detail: UPDATE_DETAIL },
    ])
    expect(updateTitle('1.0.0')).toBe('New version ready — 1.0.0')
    action('Later')?.run()
    expect(toasts.items).toEqual([])
    expect(install).not.toHaveBeenCalled()
  })

  it('Restart now installs through the close-app check', async () => {
    const { store, action, install, toasts } = setup()
    await store.check()
    action('Restart now')?.run()
    await vi.waitFor(() => expect(install).toHaveBeenCalledOnce())
    expect(toasts.items).toEqual([])
  })

  it('nothing new, or a failed check: no popup, and it tries again later', async () => {
    const { store, toasts, check } = setup(() =>
      Promise.reject({ code: 'update', message: 'offline' }),
    )
    await store.check()
    check.mockResolvedValueOnce(null)
    await store.check()
    expect(toasts.items).toEqual([])
    expect(check).toHaveBeenCalledTimes(2)
  })

  it('checks after the start, then every few hours; not again once one is ready', async () => {
    vi.useFakeTimers()
    const { store, check } = setup(() => Promise.resolve(null))
    const stop = store.start()
    expect(check).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(UPDATE_FIRST_CHECK_DELAY_MS)
    expect(check).toHaveBeenCalledTimes(1)
    check.mockResolvedValue(READY)
    await vi.advanceTimersByTimeAsync(UPDATE_CHECK_INTERVAL_MS)
    expect(store.ready).toEqual(READY)
    await vi.advanceTimersByTimeAsync(UPDATE_CHECK_INTERVAL_MS)
    expect(check).toHaveBeenCalledTimes(2)
    stop()
  })
})
