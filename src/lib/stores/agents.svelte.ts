import { AGENT_NOTIFY_INTERVAL_MS } from '../constants'
import {
  agentNotify,
  agentsInstalled,
  type AgentInfo,
  type AgentNotFound,
  type AgentStateChange,
  type NeedKind,
  type SetupAction,
} from '../ipc/agents'
import type { Settings } from '../ipc/settings'
import type { AppError, SessionId, TabId } from '../ipc/types'
import { playAlertSound } from '../utils/sound'
import { serverFolders, type ServerFoldersStore } from './server-folders.svelte'
import { settings } from './settings.svelte'
import { tabLabel, tabs, type AgentNeed, type Tab, type TabsStore } from './tabs.svelte'

/** Popup text when the agent gave none of its own. */
const NEED_TEXTS: Record<NeedKind, string> = {
  permission: 'Waiting for your permission',
  question: 'Waiting for your answer',
  auth: 'Waiting for you to log in',
}
const NEED_TEXT_UNKNOWN = 'Waiting for you'

/** What a tab's agent needs, as one line. */
export function needText(need: AgentNeed | null): string {
  return need?.message ?? (need?.kind ? NEED_TEXTS[need.kind] : NEED_TEXT_UNKNOWN)
}

/**
 * Agents: popups and notifications when one needs you, the list of installed
 * agents, and install / update tabs (workflows 03, 05, 12). The state itself
 * lives on each tab.
 */
export class AgentsStore {
  /** Installed agents; null = not checked yet. */
  installed = $state.raw<AgentInfo[] | null>(null)
  checking = $state(false)
  /** The last check failed. */
  checkError = $state.raw<AppError | null>(null)
  /** The app window has the focus. */
  windowFocused = true
  /** An action failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  #homes: Pick<ServerFoldersStore, 'homeAt'>
  /** Settings → Notifications. */
  #prefs: () => Settings['notifications']
  /** Plays the alert sound (replaced in tests). */
  #sound: () => void
  /** Last notification per tab (Unix ms). */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- nothing draws this
  #notifiedAt = new Map<TabId, number>()
  #checkAgain = false

  constructor(
    tabsStore: TabsStore,
    homes: Pick<ServerFoldersStore, 'homeAt'>,
    prefs: () => Settings['notifications'],
    sound: () => void = playAlertSound,
  ) {
    this.#tabs = tabsStore
    this.#homes = homes
    this.#prefs = prefs
    this.#sound = sound
  }

  /** Tabs whose agent needs you while you look at something else (ui-spec §5.6). */
  get popups(): Tab[] {
    if (!this.#prefs().popup) return []
    return this.#tabs.tabs.filter(
      (tab) =>
        tab.state === 'needs' &&
        !tab.popupClosed &&
        (this.#tabs.showWelcome || this.#tabs.settingsActive || tab.id !== this.#tabs.activeId),
    )
  }

  label(tab: Tab): string {
    return tabLabel(tab, this.#homes.homeAt(tab.location))
  }

  /** `agent://state`. */
  applyState(change: AgentStateChange): void {
    const tab = this.#tabs.bySession(change.sessionId)
    if (!tab) return
    const before = tab.state
    this.#tabs.applyAgentState(change)
    if (tab.state === 'needs' && before !== 'needs' && !this.#lookingAt(tab)) this.#alert(tab)
    // An install / update tab has finished.
    if (tab.setup && !tab.server && before === 'working' && tab.state !== 'working')
      void this.check()
  }

  /** `agent://not-found`. */
  applyNotFound({ sessionId, agent }: AgentNotFound): void {
    const tab = this.#tabs.bySession(sessionId)
    if (tab) this.#tabs.setMissingAgent(tab.id, agent)
  }

  /** A system notification was clicked. */
  openSession(sessionId: SessionId): void {
    const tab = this.#tabs.bySession(sessionId)
    if (tab) this.#tabs.select(tab.id)
  }

  /** Look for installed agents (again). */
  async check(): Promise<void> {
    if (this.checking) {
      this.#checkAgain = true // Something changed while the check runs.
      return
    }
    this.checking = true
    do {
      this.#checkAgain = false
      try {
        this.installed = await agentsInstalled()
        this.checkError = null
      } catch (error) {
        // A check asked for meanwhile still runs (an install just finished).
        this.checkError = error as AppError
      }
    } while (this.#checkAgain)
    this.checking = false
  }

  /** Install or update an agent in a new tab, here or on `server`, where you see what runs. */
  setup(agent: string, action: SetupAction, server?: Pick<Tab, 'location' | 'server'>): void {
    const tab = server?.server
      ? this.#tabs.add(null, server.location, server.server)
      : this.#tabs.add(this.#tabs.active?.server ? null : (this.#tabs.active?.folder ?? null))
    tab.setup = { agent, action }
    tab.name = `${action} · ${agent}`
  }

  /** The window has the focus and shows this tab's terminal. */
  #lookingAt(tab: Tab): boolean {
    const shown =
      tab.id === this.#tabs.activeId && !this.#tabs.showWelcome && !this.#tabs.settingsActive
    return this.windowFocused && shown
  }

  /** System notification (window in the background) and sound, as the settings say. */
  #alert(tab: Tab): void {
    const prefs = this.#prefs()
    const notify = prefs.system && !this.windowFocused
    // Nothing to do: don't start the quiet time either.
    if (!tab.sessionId || (!notify && !prefs.sound)) return
    const now = Date.now()
    const last = this.#notifiedAt.get(tab.id) ?? 0
    if (now - last < AGENT_NOTIFY_INTERVAL_MS) return
    this.#notifiedAt.set(tab.id, now)
    if (prefs.sound) this.#sound()
    if (!notify) return
    agentNotify(tab.sessionId, `${this.label(tab)} needs you`, needText(tab.need)).catch(
      (error: AppError) => this.onError("Couldn't show a notification", error),
    )
  }
}

export const agents = new AgentsStore(tabs, serverFolders, () => settings.value.notifications)
