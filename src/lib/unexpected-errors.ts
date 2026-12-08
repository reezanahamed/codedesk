import { UNEXPECTED_ERROR_TITLE } from './constants'
import { toAppError } from './ipc/invoke'
import type { ToastStore } from './stores/toasts.svelte'

/**
 * Shows errors nothing else handled (a failed promise nobody waited for, an
 * exception in an event handler) as one error popup each, instead of failing
 * silently. The same message is shown once while its popup is open. Returns a
 * function that stops watching.
 */
export function watchUnexpectedErrors(target: Window, toasts: ToastStore): () => void {
  const show = (reason: unknown) => {
    const error = toAppError(reason)
    const open = toasts.items.some(
      (toast) => toast.title === UNEXPECTED_ERROR_TITLE && toast.detail === error.message,
    )
    if (!open) toasts.error(UNEXPECTED_ERROR_TITLE, error)
  }
  const rejected = (event: PromiseRejectionEvent) => show(event.reason)
  const thrown = (event: ErrorEvent) => show(event.error ?? event.message)
  target.addEventListener('unhandledrejection', rejected)
  target.addEventListener('error', thrown)
  return () => {
    target.removeEventListener('unhandledrejection', rejected)
    target.removeEventListener('error', thrown)
  }
}
