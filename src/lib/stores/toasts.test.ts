import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { INFO_TOAST_TIMEOUT_MS } from '../constants'
import { toastDetails, ToastStore } from './toasts.svelte'

describe('ToastStore', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('errors stay until dismissed and carry the real message', () => {
    const store = new ToastStore()
    const id = store.error("Couldn't open the folder", { code: 'io', message: 'Permission denied' })
    vi.advanceTimersByTime(INFO_TOAST_TIMEOUT_MS * 2)
    expect(store.items).toHaveLength(1)
    expect(store.items[0]?.detail).toBe('Permission denied')
    store.dismiss(id)
    expect(store.items).toHaveLength(0)
  })

  it('info toasts close by themselves', () => {
    const store = new ToastStore()
    store.info('Saved')
    vi.advanceTimersByTime(INFO_TOAST_TIMEOUT_MS)
    expect(store.items).toHaveLength(0)
  })

  it('formats copy details', () => {
    expect(toastDetails({ title: 'A', detail: 'b' })).toBe('A\nb')
    expect(toastDetails({ title: 'A' })).toBe('A')
  })
})
