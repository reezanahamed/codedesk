import { SERVER_PROGRAM_LABEL, UNKNOWN_PROGRAM_LABEL } from '../constants'
import type { AgentSetup, AgentState, AgentStateChange, NeedKind } from '../ipc/agents'
import type { PtyForeground } from '../ipc/pty'
import type { FolderRef, Location, SessionId, TabId } from '../ipc/types'
import type { DotTone } from '../ui/types'
import { displayPath, folderName, HOME_SYMBOL } from '../utils/paths'

/**
 * Terminal tabs (ui-spec §5.1, workflow 02). Each tab owns one terminal session
 * and one folder (or none). This store is plain state: opening folders, the
 * folder picker and close confirmation live in `tab-actions.svelte.ts`.
 */

/** What an agent asks from you. */
export interface AgentNeed {
  kind: NeedKind | null
  message: string | null
}

/** A tab that came back after a restart (workflow 11). */
export interface TabRestored {
  /** The agent that ran here before (null = none). */
  agent: string | null
  /** Shows its terminal kept by the helper again: the agent may still run. */
  attached: boolean
}

export interface Tab {
  id: TabId
  location: Location
  /** Name of the saved host for server tabs; null = this computer. */
  server: string | null
  /** Absolute folder the tab works in; null = no folder ("Just a terminal"). */
  folder: string | null
  /** Name the user gave the tab (double-click); null = automatic label. */
  name: string | null
  /** Title the program set (OSC 0/2); shown in the tooltip. */
  title: string | null
  /** The tab's running terminal session, once started. */
  sessionId: SessionId | null
  /** On a server with the helper: the terminal outlives the connection. */
  keepRunning: boolean
  /** Show this running terminal of the server first, instead of a new shell. */
  attach: SessionId | null
  /** Program in the terminal's foreground (`bash`, `claude`), null = unknown. */
  program: string | null
  /** Something other than the shell runs (closing the tab would stop it). */
  busy: boolean
  state: AgentState
  /** Agent the state is about (`claude`); null = plain shell. */
  agent: string | null
  /** Set while `state` is `needs`. */
  need: AgentNeed | null
  /** The user closed the popup about the current `need`. */
  popupClosed: boolean
  /** The tab installs or updates an agent (first session only). */
  setup: AgentSetup | null
  /** Agent the shell said is not installed (shows a bar). */
  missingAgent: string | null
  /** Came back after a restart (null = opened in this run). */
  restored: TabRestored | null
  /** Creation order; terminals are drawn in this order so reordering tabs never moves them in the page. */
  seq: number
}

/** Location text for a tab without a folder (mockup screen 11). */
export const NO_FOLDER_LABEL = '~  (no folder)'

/** Words for each state — status is never shown by color alone (ui-spec §7). */
export const AGENT_STATE_LABELS: Record<AgentState, string> = {
  working: 'working',
  needs: 'needs you',
  done: 'done',
  idle: 'idle',
  shell: 'shell',
  error: 'error',
}

/** Dot color per state (ui-spec §5.5). */
export const AGENT_STATE_TONES: Record<AgentState, DotTone> = {
  working: 'accent',
  needs: 'warning',
  done: 'muted',
  idle: 'muted',
  shell: 'muted',
  error: 'danger',
}

/** The open folder of a tab (its location + folder); null without a folder. */
export function tabFolder(
  tab: Pick<Tab, 'location' | 'folder'> | null | undefined,
): FolderRef | null {
  return tab?.folder ? { location: tab.location, root: tab.folder } : null
}

/**
 * Where the tab works, for the status bar, tooltips and the file panel:
 * `~/projects/shop`, or `prod:/var/www/shop` on a server (workflow 07).
 * `home`: the home folder where the tab works (this computer or the server).
 */
export function tabPlace(
  tab: (Pick<Tab, 'folder'> & Partial<Pick<Tab, 'server'>>) | null,
  home: string | null,
): string {
  if (tab?.server) {
    return `${tab.server}:${tab.folder ? displayPath(tab.folder, home) : HOME_SYMBOL}`
  }
  return tab?.folder ? displayPath(tab.folder, home) : NO_FOLDER_LABEL
}

/**
 * The place part of a label: `shop`, `~` for home or no folder; on a server
 * `prod:shop`, or just `prod` in its home (mockup screens 19–20).
 */
export function tabFolderName(
  tab: Pick<Tab, 'folder'> & Partial<Pick<Tab, 'server'>>,
  home: string | null,
): string {
  const name = folderName(tab.folder === null ? null : displayPath(tab.folder, home))
  if (!tab.server) return name
  return name === HOME_SYMBOL ? tab.server : `${tab.server}:${name}`
}

/**
 * Tab label, first match wins (decision #85):
 * 1. the name the user gave it,
 * 2. `<foreground program> · <folder>` (ui-spec §5.1),
 * 3. on a server: `<agent or bash> · <host>` (the program can't be found there),
 *    else the program's own title (OSC) when the program can't be found,
 * 4. `shell · <folder>` until the first answer arrives.
 */
export function tabLabel(
  tab: Pick<Tab, 'name' | 'program' | 'title' | 'folder'> & Partial<Pick<Tab, 'server' | 'agent'>>,
  home: string | null,
): string {
  if (tab.name) return tab.name
  const place = tabFolderName(tab, home)
  if (tab.program) return `${tab.program} · ${place}`
  if (tab.server) return `${tab.agent ?? SERVER_PROGRAM_LABEL} · ${place}`
  if (tab.title) return tab.title
  return `${UNKNOWN_PROGRAM_LABEL} · ${place}`
}

export class TabsStore {
  tabs = $state<Tab[]>([])
  activeId = $state<TabId | null>(null)
  /** Welcome screen opened on purpose (title-bar folder name) while tabs exist. */
  welcomeRequested = $state(false)
  /** The main screen without any tab (welcome → Connect to server). */
  mainRequested = $state(false)
  /** The `settings` tab is in the tab bar (ui-spec §5.12). */
  settingsOpen = $state(false)
  /** …and shown instead of the terminal of `activeId`. */
  settingsActive = $state(false)

  #seq = 0

  readonly active = $derived(this.tabs.find((tab) => tab.id === this.activeId) ?? null)
  readonly showWelcome = $derived(
    this.welcomeRequested || (this.tabs.length === 0 && !this.mainRequested),
  )
  /** Tabs in creation order (see `Tab.seq`). */
  readonly bySeq = $derived([...this.tabs].sort((a, b) => a.seq - b.seq))

  count(state: AgentState): number {
    return this.tabs.filter((tab) => tab.state === state).length
  }

  get(id: TabId): Tab | undefined {
    return this.tabs.find((tab) => tab.id === id)
  }

  bySession(sessionId: SessionId): Tab | undefined {
    return this.tabs.find((tab) => tab.sessionId === sessionId)
  }

  /** Add a tab at the end and make it active (unless `select` is false). `folder` must already be checked. */
  add(
    folder: string | null,
    location: Location = { kind: 'local' },
    server: string | null = null,
    select = true,
  ): Tab {
    this.tabs.push({
      id: crypto.randomUUID() as TabId,
      location,
      server,
      folder,
      name: null,
      title: null,
      sessionId: null,
      keepRunning: false,
      attach: null,
      program: null,
      busy: false,
      state: 'shell',
      agent: null,
      need: null,
      popupClosed: false,
      setup: null,
      missingAgent: null,
      restored: null,
      seq: this.#seq++,
    })
    // The pushed object is now a reactive proxy; return that one.
    const tab = this.tabs[this.tabs.length - 1] as Tab
    if (select) this.select(tab.id)
    return tab
  }

  select(id: TabId): void {
    if (!this.get(id)) return
    this.mainRequested = false
    this.activeId = id
    this.welcomeRequested = false
    this.settingsActive = false
  }

  /** Select the tab at `index` (0-based); does nothing if there is none. */
  selectIndex(index: number): void {
    const tab = this.tabs[index]
    if (tab) this.select(tab.id)
  }

  /** Next (`+1`) or previous (`-1`) tab, wrapping around. */
  selectNext(step: 1 | -1): void {
    if (this.tabs.length === 0) return
    const index = this.tabs.findIndex((tab) => tab.id === this.activeId)
    const next = (index + step + this.tabs.length) % this.tabs.length
    this.selectIndex(next)
  }

  /** Remove a tab; the neighbour to the right (or left) becomes active. */
  close(id: TabId): void {
    const index = this.tabs.findIndex((tab) => tab.id === id)
    if (index < 0) return
    this.tabs.splice(index, 1)
    if (this.activeId === id) {
      this.activeId = (this.tabs[index] ?? this.tabs[index - 1])?.id ?? null
    }
  }

  /** Move a tab to `toIndex` (drag to reorder). */
  move(id: TabId, toIndex: number): void {
    const from = this.tabs.findIndex((tab) => tab.id === id)
    if (from < 0) return
    const to = Math.max(0, Math.min(toIndex, this.tabs.length - 1))
    if (from === to) return
    const [tab] = this.tabs.splice(from, 1)
    if (tab) this.tabs.splice(to, 0, tab)
  }

  /** Give a tab a name; empty text goes back to the automatic label. */
  rename(id: TabId, name: string): void {
    const tab = this.get(id)
    if (tab) tab.name = name.trim() || null
  }

  setTitle(id: TabId, title: string): void {
    const tab = this.get(id)
    if (tab) tab.title = title.trim() || null
  }

  /** A new shell started in the tab (first start or restart after exit). */
  setSession(id: TabId, sessionId: SessionId, keepRunning = false): void {
    const tab = this.get(id)
    if (!tab) return
    tab.sessionId = sessionId
    tab.keepRunning = keepRunning
    tab.program = null
    tab.busy = false
    tab.title = null
    this.#setAgent(tab, { agent: null, state: 'shell', kind: null, message: null })
    tab.missingAgent = null
  }

  /** The foreground program of a session changed (`pty://foreground`). */
  applyForeground({ sessionId, process }: PtyForeground): void {
    const tab = this.bySession(sessionId)
    if (!tab) return
    tab.program = process?.name ?? null
    tab.busy = process ? !process.isShell : false
  }

  /** What an agent does changed (`agent://state`). */
  applyAgentState(change: AgentStateChange): void {
    const tab = this.bySession(change.sessionId)
    if (tab) this.#setAgent(tab, change)
  }

  #setAgent(tab: Tab, change: Omit<AgentStateChange, 'sessionId'>): void {
    tab.agent = change.agent
    tab.state = change.state
    tab.need = change.state === 'needs' ? { kind: change.kind, message: change.message } : null
    tab.popupClosed = false
  }

  /** The restored bar is done with (Continue or Dismiss). */
  clearRestored(id: TabId): void {
    const tab = this.get(id)
    if (tab) tab.restored = null
  }

  /** The user closed the popup about what the agent needs now. */
  closePopup(id: TabId): void {
    const tab = this.get(id)
    if (tab) tab.popupClosed = true
  }

  /** Show (or with null remove) the "not installed" bar. */
  setMissingAgent(id: TabId, agent: string | null): void {
    const tab = this.get(id)
    if (tab) tab.missingAgent = agent
  }

  /** Leave the welcome screen, also when there is no tab yet. */
  openMain(): void {
    this.welcomeRequested = false
    this.mainRequested = true
  }

  openWelcome(): void {
    this.mainRequested = false
    this.welcomeRequested = true
  }

  closeWelcome(): void {
    this.welcomeRequested = false
  }

  /** Open (or go to) the settings tab. Works without any terminal tab, too. */
  openSettings(): void {
    this.settingsOpen = true
    this.settingsActive = true
    this.welcomeRequested = false
    if (this.tabs.length === 0) this.mainRequested = true
  }

  /** Close the settings tab: back to the terminal, or to Welcome without one. */
  closeSettings(): void {
    this.settingsOpen = false
    this.settingsActive = false
    if (this.tabs.length === 0) this.mainRequested = false
  }
}

export const tabs = new TabsStore()
