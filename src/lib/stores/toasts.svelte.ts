import { INFO_TOAST_TIMEOUT_MS } from '../constants'
import type { AppError } from '../ipc/types'

/** ui-spec §5.6b: one shared popup for update / error / info messages. */
export type ToastKind = 'info' | 'error' | 'update'

export interface ToastAction {
  label: string
  /** Primary = accent filled button. */
  primary?: boolean
  run: () => void
}

export interface ToastItem {
  id: number
  kind: ToastKind
  title: string
  /** Extra text. For errors: the real error message (shown in mono). */
  detail?: string
  actions: ToastAction[]
}

export type NewToast = Omit<ToastItem, 'id' | 'actions'> & { actions?: ToastAction[] }

/** Open popups, newest last. Errors stay until dismissed; info closes by itself. */
export class ToastStore {
  items = $state<ToastItem[]>([])
  #nextId = 1

  show(toast: NewToast): number {
    const id = this.#nextId++
    this.items.push({ ...toast, id, actions: toast.actions ?? [] })
    if (toast.kind === 'info') setTimeout(() => this.dismiss(id), INFO_TOAST_TIMEOUT_MS)
    return id
  }

  dismiss(id: number): void {
    this.items = this.items.filter((toast) => toast.id !== id)
  }

  info(title: string, detail?: string): number {
    return this.show({ kind: 'info', title, detail })
  }

  /** Show an error from IPC. `title` says what failed in plain words. */
  error(title: string, error: AppError): number {
    return this.show({ kind: 'error', title, detail: error.message })
  }
}

/** Text put on the clipboard by an error toast's "Copy details". */
export function toastDetails(toast: Pick<ToastItem, 'title' | 'detail'>): string {
  return toast.detail ? `${toast.title}\n${toast.detail}` : toast.title
}

export const toasts = new ToastStore()
