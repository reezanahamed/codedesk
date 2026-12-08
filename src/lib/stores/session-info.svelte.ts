import type { AppError, SessionId } from '../ipc/types'
import { usageContext, usageSessions, type ContextList, type SessionInfo } from '../ipc/usage'
import { tabs, type TabsStore } from './tabs.svelte'
import { CLAUDE_AGENT } from './usage.svelte'

/** Claude's full list: not asked for / being read / read / can't be read. */
export type ContextState = 'none' | 'loading' | 'loaded' | 'failed'

/** Model, effort and context of the selected tab's agent (ui-spec §5.9). */
export class SessionInfoStore {
  infos = $state.raw<SessionInfo[]>([])
  /** The details popup is open for this terminal. */
  openFor = $state<SessionId | null>(null)
  contextState = $state<ContextState>('none')
  /** Set while `contextState` is `loaded`, and while it is read again. */
  context = $state.raw<ContextList | null>(null)
  /** An action failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  /** A hidden claude runs: only one at a time. */
  #reading = false
  /** Counts the reads asked for: one asked during a read means "read again". */
  #asked = 0

  constructor(tabsStore: TabsStore) {
    this.#tabs = tabsStore
  }

  /** The agent in the selected tab; null = none. */
  get active(): SessionInfo | null {
    const sessionId = this.#tabs.active?.sessionId
    return this.infos.find((info) => info.sessionId === sessionId) ?? null
  }

  get popupOpen(): boolean {
    return this.active !== null && this.active.sessionId === this.openFor
  }

  async load(): Promise<void> {
    try {
      this.infos = await usageSessions()
    } catch (error) {
      this.onError("Couldn't read model and context", error as AppError)
    }
  }

  /** `usage://sessions`. */
  apply(infos: SessionInfo[]): void {
    this.infos = infos
    // The agent has ended (or a second one runs in the same terminal later).
    if (!infos.some((info) => info.sessionId === this.openFor)) this.close()
  }

  /** Open the popup of the selected tab; for claude, read the full list. */
  open(): void {
    const info = this.active
    if (!info) return
    this.close()
    this.openFor = info.sessionId
    if (info.agent === CLAUDE_AGENT && info.found) void this.refresh()
  }

  close(): void {
    this.openFor = null
    this.contextState = 'none'
    this.context = null
  }

  /** Read claude's full list (again). */
  async refresh(): Promise<void> {
    this.contextState = 'loading'
    this.#asked += 1
    if (this.#reading) return // The loop below sees what is wanted now.
    this.#reading = true
    while (this.contextState === 'loading' && this.openFor !== null) {
      const sessionId = this.openFor
      const asked = this.#asked
      // Every problem has the same answer: the totals and a hint.
      const context = await usageContext(sessionId).catch(() => null)
      // Another terminal, or refresh pressed meanwhile: read again.
      if (this.openFor !== sessionId || this.#asked !== asked) continue
      this.context = context
      this.contextState = context ? 'loaded' : 'failed'
    }
    this.#reading = false
  }
}

export const sessionInfo = new SessionInfoStore(tabs)
