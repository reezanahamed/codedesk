import { UPDATE_CHECK_INTERVAL_MS, UPDATE_FIRST_CHECK_DELAY_MS } from '../constants'
import { updateCheck, updateInstall, type UpdateReady } from '../ipc/update'
import { closeApp, type CloseAppStore } from './close-app.svelte'
import { toasts, type ToastStore } from './toasts.svelte'

/** ui-spec §5.6b. */
export const UPDATE_DETAIL = 'Restart to update. Your tabs come back after restart.'

export function updateTitle(version: string): string {
  return `New version ready — ${version}`
}

/**
 * New versions (13.8, decision #261): checks a while after the start and then
 * every few hours. A newer version is downloaded first; then a popup offers
 * Later / Restart now. Failed checks stay quiet (Rust logs them).
 */
export class UpdateStore {
  /** Downloaded and waiting; no more checks once one is ready. */
  ready = $state<UpdateReady | null>(null)

  #toasts: ToastStore
  #closeApp: CloseAppStore
  #check: () => Promise<UpdateReady | null>
  #install: () => Promise<void>
  #checking = false

  constructor(
    toastStore: ToastStore,
    closeAppStore: CloseAppStore,
    check = updateCheck,
    install = updateInstall,
  ) {
    this.#toasts = toastStore
    this.#closeApp = closeAppStore
    this.#check = check
    this.#install = install
  }

  /** Starts the checks; returns a stop function. */
  start(): () => void {
    const tick = () => void this.check()
    let interval: ReturnType<typeof setInterval> | undefined
    const first = setTimeout(() => {
      tick()
      interval = setInterval(tick, UPDATE_CHECK_INTERVAL_MS)
    }, UPDATE_FIRST_CHECK_DELAY_MS)
    return () => {
      clearTimeout(first)
      clearInterval(interval)
    }
  }

  async check(): Promise<void> {
    if (this.ready || this.#checking) return
    this.#checking = true
    try {
      const found = await this.#check()
      if (found) this.#offer(found)
    } catch {
      // Offline or GitHub unreachable: the next check tries again.
    } finally {
      this.#checking = false
    }
  }

  /** "Restart now": like closing, it asks first while programs run. */
  restart(): Promise<void> {
    return this.#closeApp.restart(this.#install)
  }

  #offer(found: UpdateReady): void {
    this.ready = found
    const id = this.#toasts.show({
      kind: 'update',
      title: updateTitle(found.version),
      detail: UPDATE_DETAIL,
      actions: [
        { label: 'Later', run: () => this.#toasts.dismiss(id) },
        {
          label: 'Restart now',
          primary: true,
          run: () => {
            this.#toasts.dismiss(id)
            void this.restart()
          },
        },
      ],
    })
  }
}

export const updates = new UpdateStore(toasts, closeApp)
