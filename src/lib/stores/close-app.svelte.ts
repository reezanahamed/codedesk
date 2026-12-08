import type { DotTone } from '../ui/types'
import { destroyWindow } from '../ipc/window'
import type { AppError } from '../ipc/types'
import { agents } from './agents.svelte'
import {
  AGENT_STATE_LABELS,
  AGENT_STATE_TONES,
  tabs,
  type Tab,
  type TabsStore,
} from './tabs.svelte'

/** State word of a running program that is not a reporting agent. */
const RUNNING_LABEL = 'running'

/** One program that closing the app stops (a row in the dialog). */
export interface StoppedProgram {
  label: string
  /** `working`, `needs you`, … or `running`. */
  state: string
  tone: DotTone
  /** On a server (without the helper). */
  remote: boolean
  isAgent: boolean
}

/**
 * Closing the app (workflow 11, screen 6): asks first while programs run that
 * closing would stop. Server tabs with the helper are safe: they keep running.
 */
export class CloseAppStore {
  /** The dialog shows. */
  asking = $state(false)
  /** What asked: the window's close button, or "Restart now" of an update. */
  reason = $state<'close' | 'restart'>('close')
  /** Closing failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}
  /** Right before the window closes: save what is still pending. */
  beforeClose: () => void = () => {}

  #tabs: TabsStore
  #label: (tab: Tab) => string
  #destroy: () => Promise<void>
  /** For a restart: installs the update and restarts (instead of `#destroy`). */
  #restart: (() => Promise<void>) | null = null

  constructor(
    tabsStore: TabsStore,
    label: (tab: Tab) => string,
    destroy: () => Promise<void> = destroyWindow,
  ) {
    this.#tabs = tabsStore
    this.#label = label
    this.#destroy = destroy
  }

  /** Programs that end with the app, in tab order. */
  get stopped(): StoppedProgram[] {
    return this.#tabs.tabs.filter(stopsWithApp).map((tab) => {
      const isAgent = tab.agent !== null && tab.state !== 'shell'
      return {
        label: this.#label(tab),
        state: isAgent ? AGENT_STATE_LABELS[tab.state] : RUNNING_LABEL,
        tone: isAgent ? AGENT_STATE_TONES[tab.state] : 'muted',
        remote: tab.server !== null,
        isAgent,
      }
    })
  }

  /** Servers whose tabs keep running there (the helper keeps them). */
  get keptServers(): string[] {
    const names = this.#tabs.tabs.filter((tab) => tab.keepRunning).map((tab) => tab.server)
    return names.filter((name, i): name is string => name !== null && names.indexOf(name) === i)
  }

  /**
   * The window wants to close. `true` = keep it open and ask (something would
   * stop); `false` = let it close.
   */
  request(): boolean {
    if (this.asking) return true
    this.reason = 'close'
    this.#restart = null
    this.asking = this.stopped.length > 0
    if (!this.asking) this.beforeClose()
    return this.asking
  }

  cancel(): void {
    this.asking = false
  }

  /**
   * Restart for an update (13.8): asks first like closing, as the restart stops
   * the same programs. `install` installs the update and restarts the app.
   */
  async restart(install: () => Promise<void>): Promise<void> {
    if (this.asking) return
    this.reason = 'restart'
    this.#restart = install
    this.asking = this.stopped.length > 0
    if (!this.asking) await this.confirm()
  }

  /** "Close anyway" / "Restart anyway". */
  async confirm(): Promise<void> {
    this.beforeClose()
    const restart = this.#restart
    try {
      await (restart ?? this.#destroy)()
    } catch (error) {
      this.asking = false
      const title = restart ? "Couldn't install the update" : "Couldn't close the app"
      this.onError(title, error as AppError)
    }
  }
}

/** Its program ends when the app closes: something other than the shell runs, not kept by the helper. */
function stopsWithApp(tab: Tab): boolean {
  if (tab.keepRunning || !tab.sessionId) return false
  return tab.busy || (tab.agent !== null && tab.state !== 'shell')
}

export const closeApp = new CloseAppStore(tabs, (tab) => agents.label(tab))
