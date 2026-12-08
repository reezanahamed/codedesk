import { SESSION_INFO_ASKED_STATE_KEY, USAGE_ASKED_STATE_KEY } from '../constants'
import { configGet, configSet } from '../ipc/config'
import type { AgentStateChange } from '../ipc/agents'
import type { AppError } from '../ipc/types'
import { usageConnectClaude, usageDisconnectClaude, usageGet, type AgentUsage } from '../ipc/usage'
import { tabs, type TabsStore } from './tabs.svelte'

/** The agent whose limits need permission (Rust: `claude_bridge::CLAUDE`). */
export const CLAUDE_AGENT = 'claude'

/** Claude and Codex limits, and connecting Claude (ui-spec §5.4, screen 5). */
export class UsageStore {
  agents = $state.raw<AgentUsage[]>([])
  /** The Connect window is open. */
  asking = $state(false)
  /** Connecting or disconnecting runs. */
  busy = $state(false)
  /** An action failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  /** The question was shown by itself once (or that isn't known yet): don't show it again. */
  #asked = { connect: true, sessionInfo: true }

  constructor(tabsStore: TabsStore) {
    this.#tabs = tabsStore
  }

  async load(): Promise<void> {
    try {
      this.agents = await usageGet()
      this.#asked = {
        connect: (await configGet(USAGE_ASKED_STATE_KEY)) === true,
        sessionInfo: (await configGet(SESSION_INFO_ASKED_STATE_KEY)) === true,
      }
    } catch (error) {
      this.onError("Couldn't read the usage limits", error as AppError)
    }
  }

  /** Claude's limits and permissions; undefined until loaded. */
  get claude(): AgentUsage | undefined {
    return this.agents.find((usage) => usage.agent === CLAUDE_AGENT)
  }

  /** `usage://updated`. */
  apply(usage: AgentUsage[]): void {
    this.agents = usage
  }

  /**
   * `agent://state`: the first time claude runs on this computer, ask to connect.
   * Users who connected before v0.4.1 are asked once more: more is saved now.
   */
  applyAgentState({ sessionId, agent }: AgentStateChange): void {
    if (agent !== CLAUDE_AGENT) return
    const tab = this.#tabs.bySession(sessionId)
    if (!tab || tab.location.kind !== 'local' || tab.setup) return
    if (!this.claude || this.claude.sessionInfo) return
    const question = this.claude.connected ? 'sessionInfo' : 'connect'
    if (this.#asked[question]) return
    this.#asked[question] = true
    this.asking = true
    const key = question === 'connect' ? USAGE_ASKED_STATE_KEY : SESSION_INFO_ASKED_STATE_KEY
    configSet(key, true).catch((error: AppError) =>
      this.onError("Couldn't save your answer", error),
    )
  }

  ask(): void {
    this.asking = true
  }

  cancel(): void {
    this.asking = false
  }

  async connect(): Promise<void> {
    await this.#change("Couldn't connect Claude usage", usageConnectClaude)
    this.asking = false
  }

  /** Resolves to true when the setting is back as it was. */
  disconnect(): Promise<boolean> {
    return this.#change("Couldn't disconnect Claude usage", usageDisconnectClaude)
  }

  async #change(failure: string, action: () => Promise<AgentUsage[]>): Promise<boolean> {
    if (this.busy) return false
    this.busy = true
    try {
      this.agents = await action()
      return true
    } catch (error) {
      this.onError(failure, error as AppError)
      return false
    } finally {
      this.busy = false
    }
  }
}

export const usage = new UsageStore(tabs)
