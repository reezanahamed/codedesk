import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { ToastStore } from './stores/toasts.svelte'
import { UNEXPECTED_ERROR_TITLE } from './constants'
import { watchUnexpectedErrors } from './unexpected-errors'

/** jsdom has no PromiseRejectionEvent: an Event with the same field. */
function rejection(reason: unknown): Event {
  return Object.assign(new Event('unhandledrejection'), { reason })
}

describe('watchUnexpectedErrors (12.20)', () => {
  let toasts: ToastStore
  let stop: () => void

  beforeEach(() => {
    toasts = new ToastStore()
    stop = watchUnexpectedErrors(window, toasts)
  })
  afterEach(() => stop())

  it('shows a failed promise nobody waited for, once while it is open', () => {
    window.dispatchEvent(rejection({ code: 'fs_io', message: 'disk full' }))
    window.dispatchEvent(rejection({ code: 'fs_io', message: 'disk full' }))
    expect(toasts.items).toHaveLength(1)
    expect(toasts.items[0]).toMatchObject({
      kind: 'error',
      title: UNEXPECTED_ERROR_TITLE,
      detail: 'disk full',
    })
    toasts.dismiss(toasts.items[0]?.id ?? 0)
    window.dispatchEvent(rejection(new Error('disk full')))
    expect(toasts.items).toHaveLength(1)
  })

  it('shows an exception from an event handler', () => {
    window.dispatchEvent(new ErrorEvent('error', { error: new Error('boom'), message: 'boom' }))
    expect(toasts.items.map((toast) => toast.detail)).toEqual(['boom'])
  })

  it('stops watching', () => {
    stop()
    window.dispatchEvent(rejection('late'))
    expect(toasts.items).toEqual([])
  })
})
