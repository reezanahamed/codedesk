import { OPEN_TABS_STATE_KEY, TABS_SAVE_DEBOUNCE_MS } from '../constants'
import { configGet, configSet } from '../ipc/config'
import type { AppError, HostId, SessionId, TabId } from '../ipc/types'
import { debounce } from '../utils/debounce'
import { formatCount } from '../utils/format'
import { folders, type FoldersStore } from './folders.svelte'
import { ssh, type SshStore } from './ssh.svelte'
import { tabs, type Tab, type TabsStore } from './tabs.svelte'

/** `ssh_*` error code of a server that is not saved any more. */
const HOST_NOT_FOUND = 'ssh_host_not_found'

/** One saved tab (workflow 11: "tabs come back"). */
export interface SavedTab {
  /** Name the user gave it; null = automatic label. */
  name: string | null
  folder: string | null
  /** null = this computer. */
  host: SavedHost | null
  /** The agent that ran in it when the app closed. */
  agent: string | null
}

/** Where a server tab was. */
export interface SavedHost {
  id: HostId
  /** For messages while it connects. */
  name: string
  /** Its terminal kept by the helper (re-attached if it still runs). */
  sessionId: SessionId | null
}

export interface SavedTabs {
  tabs: SavedTab[]
  /** Index of the active tab; null = none. */
  active: number | null
}

const isText = (value: unknown): value is string => typeof value === 'string'
const isTextOrNull = (value: unknown): value is string | null => value === null || isText(value)

function parseHost(value: unknown): SavedHost | null | undefined {
  if (value === null) return null
  if (typeof value !== 'object') return undefined
  const host = value as Record<string, unknown>
  if (!isText(host.id) || !isText(host.name) || !isTextOrNull(host.sessionId)) return undefined
  return { id: host.id as HostId, name: host.name, sessionId: host.sessionId as SessionId | null }
}

function parseTab(value: unknown): SavedTab | null {
  if (typeof value !== 'object' || value === null) return null
  const tab = value as Record<string, unknown>
  const host = parseHost(tab.host)
  if (host === undefined || !isTextOrNull(tab.name) || !isTextOrNull(tab.folder)) return null
  if (!isTextOrNull(tab.agent)) return null
  return { name: tab.name, folder: tab.folder, host, agent: tab.agent }
}

/** The saved tabs; broken entries are left out, a broken list is `null`. */
export function parseSavedTabs(value: unknown): SavedTabs | null {
  if (typeof value !== 'object' || value === null) return null
  const saved = value as Record<string, unknown>
  if (!Array.isArray(saved.tabs)) return null
  const list = saved.tabs.map(parseTab).filter((tab) => tab !== null)
  const active =
    typeof saved.active === 'number' && Number.isInteger(saved.active) && saved.active >= 0
      ? saved.active
      : null
  return { tabs: list, active: active !== null && active < list.length ? active : null }
}

/**
 * Saves the open tabs on every change and brings them back at the next start
 * (workflow 11, decision #213). Install tabs are not saved.
 */
export class TabRestore {
  /** Something went wrong; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  #folders: Pick<FoldersStore, 'open'>
  #ssh: Pick<SshStore, 'restore' | 'connectionOf'>
  /**
   * Server tabs not back (yet): still connecting, or the server couldn't be
   * reached. Saved as they were, at their old place, so the next start tries
   * again (review v0.6.0 #6, #8). With their index in the saved list.
   */
  #waiting = $state.raw<[number, SavedTab][]>([])
  /** Saved index of each tab that came back. */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- nothing draws this
  #order = new Map<TabId, number>()
  /** The saved active tab, and the tab selected after the local ones came back. */
  #savedActive: number | null = null
  #chosen = $state.raw<TabId | null>(null)
  #written = ''
  /** Saved tabs were read: before that, saving would write over them. */
  #ready = false
  #saveFailing = false

  #save = debounce(() => {
    const text = JSON.stringify(this.snapshot())
    if (text === this.#written) return
    configSet(OPEN_TABS_STATE_KEY, JSON.parse(text)).then(
      () => {
        this.#written = text
        this.#saveFailing = false
      },
      (error: AppError) => {
        if (!this.#saveFailing) this.onError("Couldn't save the open tabs", error)
        this.#saveFailing = true
      },
    )
  }, TABS_SAVE_DEBOUNCE_MS)

  constructor(
    tabsStore: TabsStore,
    foldersStore: Pick<FoldersStore, 'open'>,
    sshStore: Pick<SshStore, 'restore' | 'connectionOf'>,
  ) {
    this.#tabs = tabsStore
    this.#folders = foldersStore
    this.#ssh = sshStore
  }

  /** The tabs as they would be saved now (reactive). */
  snapshot(): SavedTabs {
    const saved: SavedTab[] = []
    let active: number | null = null
    const waiting = [...this.#waiting].sort(([a], [b]) => a - b)
    // The saved active tab still waits, and the user hasn't picked another one.
    const activeWaits =
      this.#tabs.activeId === this.#chosen && waiting.some(([index]) => index === this.#savedActive)
    let next = 0
    const addWaiting = (before: number) => {
      for (; next < waiting.length && (waiting[next] as [number, SavedTab])[0] < before; next++) {
        const [index, entry] = waiting[next] as [number, SavedTab]
        if (activeWaits && index === this.#savedActive) active = saved.length
        saved.push(entry)
      }
    }
    for (const tab of this.#tabs.tabs) {
      const entry = this.#entry(tab)
      if (!entry) continue
      addWaiting(this.#order.get(tab.id) ?? Infinity)
      if (!activeWaits && tab.id === this.#tabs.activeId) active = saved.length
      saved.push(entry)
    }
    addWaiting(Infinity)
    return { tabs: saved, active }
  }

  /** Call from an effect: saves (debounced) when the snapshot changed. */
  track(): void {
    JSON.stringify(this.snapshot())
    if (this.#ready) this.#save()
  }

  /** Save a pending change now (before the window closes). */
  flush(): void {
    this.#save.flush()
  }

  /**
   * Brings the saved tabs back. Local tabs first, in order; server tabs follow
   * when their server is connected. `false` = nothing came back (the app then
   * opens the last folder, as before).
   */
  async restore(): Promise<boolean> {
    try {
      return await this.#restore()
    } finally {
      this.#ready = true
      this.#save()
    }
  }

  async #restore(): Promise<boolean> {
    let saved: SavedTabs | null
    try {
      saved = parseSavedTabs(await configGet(OPEN_TABS_STATE_KEY))
    } catch (error) {
      this.onError("Couldn't load the open tabs", error as AppError)
      return false
    }
    if (!saved || saved.tabs.length === 0) return false
    const order = this.#order
    // Local bookkeeping while restoring; nothing draws it.
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const servers = new Map<HostId, { name: string; entries: [number, SavedTab][] }>()
    let gone = 0
    for (const [index, entry] of saved.tabs.entries()) {
      if (entry.host) {
        const group = servers.get(entry.host.id) ?? { name: entry.host.name, entries: [] }
        group.entries.push([index, entry])
        servers.set(entry.host.id, group)
        continue
      }
      try {
        const folder = entry.folder === null ? null : await this.#folders.open(entry.folder)
        const tab = this.#tabs.add(folder, { kind: 'local' }, null, false)
        mark(tab, entry)
        order.set(tab.id, index)
      } catch {
        gone++
      }
    }
    if (gone > 0) {
      const message = gone === 1 ? 'Its folder is gone.' : 'Their folders are gone.'
      this.onError(`${formatCount(gone, 'tab')} didn't come back`, {
        code: 'fs_not_found',
        message,
      })
    }
    this.#selectRestored(order, saved.active)
    this.#waiting = [...servers.values()].flatMap((group) => group.entries)
    this.#savedActive = saved.active
    this.#chosen = this.#tabs.activeId
    for (const [hostId, group] of servers) void this.#restoreServer(hostId, group)
    return order.size > 0 || servers.size > 0
  }

  async #restoreServer(
    hostId: HostId,
    group: { name: string; entries: [number, SavedTab][] },
  ): Promise<void> {
    const entries = group.entries.map(([, entry]) => ({
      folder: entry.folder,
      sessionId: entry.host?.sessionId ?? null,
    }))
    const order = this.#order
    let keep = false
    try {
      // Empty when the user cancelled the login: they don't want them now.
      const restored = await this.#ssh.restore(hostId, group.name, entries)
      restored.forEach((tab, i) => {
        const [index, entry] = group.entries[i] as [number, SavedTab]
        mark(tab, entry)
        order.set(tab.id, index)
        this.#place(tab, order)
        // Only if the user hasn't picked another tab meanwhile.
        const untouched = this.#tabs.activeId === this.#chosen || this.#tabs.activeId === null
        if (index === this.#savedActive && untouched) this.#tabs.select(tab.id)
      })
      if (this.#tabs.activeId === null && restored[0]) this.#tabs.select(restored[0].id)
    } catch (caught) {
      const error = caught as AppError
      // A deleted server never comes back; anything else may next time.
      keep = error.code !== HOST_NOT_FOUND
      const later = keep ? ' They come back at the next start if it can be reached.' : ''
      this.onError(`Couldn't reconnect to ${group.name}`, {
        ...error,
        message: `${error.message}${later}`,
      })
    } finally {
      if (!keep) {
        const done = group.entries.map(([, entry]) => entry)
        this.#waiting = this.#waiting.filter(([, entry]) => !done.includes(entry))
      }
    }
  }

  #entry(tab: Tab): SavedTab | null {
    if (tab.setup) return null
    // A restored bar not used yet stays for the next start (#9).
    const running = tab.agent !== null && tab.state !== 'shell' ? tab.agent : null
    const agent = running ?? tab.restored?.agent ?? null
    const base = { name: tab.name, folder: tab.folder, agent }
    if (tab.location.kind === 'local') return { ...base, host: null }
    const connection = this.#ssh.connectionOf(tab)
    if (!connection || !tab.server) return null
    const sessionId = tab.keepRunning ? (tab.attach ?? tab.sessionId) : null
    return { ...base, host: { id: connection.hostId, name: tab.server, sessionId } }
  }

  /** The saved active tab, else the first one that came back. */
  #selectRestored(order: Map<TabId, number>, active: number | null): void {
    const ids = [...order.keys()]
    const chosen = ids.find((id) => order.get(id) === active) ?? ids[0]
    if (chosen) this.#tabs.select(chosen)
  }

  /** A late tab goes back between the tabs that were before and after it. */
  #place(tab: Tab, order: Map<TabId, number>): void {
    const mine = order.get(tab.id) ?? Infinity
    const before = this.#tabs.tabs.filter(
      (other) => other.id !== tab.id && (order.get(other.id) ?? Infinity) < mine,
    ).length
    this.#tabs.move(tab.id, before)
  }
}

function mark(tab: Tab, entry: SavedTab): void {
  tab.name = entry.name
  tab.restored = { agent: entry.agent, attached: tab.attach !== null }
}

export const tabRestore = new TabRestore(tabs, folders, ssh)
