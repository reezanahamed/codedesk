import { AGENT_SIGNALS_FLUSH_MS, AGENT_SIGNALS_MAX } from '../../lib/constants'
import { agentSignals, type AgentSignal } from '../../lib/ipc/agents'
import type { SessionId } from '../../lib/ipc/types'

/** Spinner frames differ, what they say doesn't. */
const SPINNER = /^[⠀-⣿]/
const SPINNER_PLACEHOLDER = '⣿'

/**
 * Sends agent signals (status reports, titles, bells…) of one session to Rust:
 * in order, one call at a time, in small batches. A program that prints thousands
 * of them can't flood the app: the oldest are dropped.
 */
export class SignalQueue {
  #pending: AgentSignal[] = []
  #sessionId: SessionId | null = null
  #timer: ReturnType<typeof setTimeout> | null = null
  #sending = false
  #lastTitle: string | null = null

  /** The session is known now; signals seen before are sent too. */
  start(sessionId: SessionId): void {
    this.#sessionId = sessionId
    this.#schedule()
  }

  push(signal: AgentSignal): void {
    if (signal.type === 'title') {
      const text = signal.text.replace(SPINNER, SPINNER_PLACEHOLDER)
      if (text === this.#lastTitle) return
      this.#lastTitle = text
      // Only the newest title matters.
      this.#pending = this.#pending.filter((s) => s.type !== 'title')
      signal = { type: 'title', text }
    } else if (signal.type === 'bell' && this.#pending.some((s) => s.type === 'bell')) {
      return
    }
    this.#pending.push(signal)
    if (this.#pending.length > AGENT_SIGNALS_MAX) this.#pending.shift()
    this.#schedule()
  }

  /** The session ended: nothing is sent any more. */
  stop(): void {
    if (this.#timer !== null) clearTimeout(this.#timer)
    this.#timer = null
    this.#sessionId = null
    this.#pending = []
  }

  #schedule(): void {
    if (!this.#sessionId || this.#sending || this.#timer !== null) return
    if (this.#pending.length === 0) return
    this.#timer = setTimeout(() => void this.#flush(), AGENT_SIGNALS_FLUSH_MS)
  }

  async #flush(): Promise<void> {
    this.#timer = null
    if (!this.#sessionId) return
    const batch = this.#pending
    this.#pending = []
    this.#sending = true
    try {
      await agentSignals(this.#sessionId, batch)
    } catch {
      // Only the tab dot would be wrong; the next signal corrects it.
    }
    this.#sending = false
    this.#schedule()
  }
}
