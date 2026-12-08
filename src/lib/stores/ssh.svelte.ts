import { SvelteMap } from 'svelte/reactivity'
import { SSH_CONNECTED_WAIT_MS, SSH_DEFAULT_PORT } from '../constants'
import {
  sshAnswer,
  sshConnect,
  sshDisconnect,
  sshHostsConfig,
  sshHostsList,
  sshHostsRemove,
  sshHostsSave,
  sshInstallHelper,
  sshRetryNow,
  sshSessions,
  sshSessionStop,
  type ConnectionInfo,
  type RunningSession,
  type SshAnswer,
  type SshConfigInfo,
  type SshHost,
  type SshHostFields,
  type SshQuestion,
} from '../ipc/ssh'
import type { AppError, ConnectionId, HostId, SessionId } from '../ipc/types'
import type { DotTone } from '../ui/types'
import { formatCount } from '../utils/format'
import { tabs, type Tab, type TabsStore } from './tabs.svelte'

/** A connection as last reported. */
export interface Connection extends ConnectionInfo {
  /** Unix ms of the next automatic try. */
  retryAt: number | null
  /** How often it was connected; a lost terminal waits for the next time. */
  times: number
}

/** A server tab to bring back (`SshStore.restore`). */
export interface RestoredServerTab {
  folder: string | null
  /** Its kept terminal on the server (with the helper); null = a fresh shell. */
  sessionId: SessionId | null
}

/** What `importConfig` did. */
export interface ImportResult {
  imported: number
  /** Hosts that couldn't be saved (already reported). */
  skipped: number
}

/** The Add / Edit host form. */
export interface HostForm extends SshHostFields {
  id: HostId | null
}

/** Connecting failed (screen 23). */
export interface ConnectFailure {
  host: SshHost
  error: AppError
  /** Open a tab when trying again works. */
  openTab: boolean
  /** See `#connect`. */
  continues?: ConnectionId
  /** The new tab's folder on the server. */
  folder?: string | null
}

/** Programs found on a server while connecting (screen 25). */
export interface StillRunning {
  connection: ConnectionInfo
  sessions: RunningSession[]
  /** "Not now" opens a tab in this folder. */
  folder?: string | null
}

/** The user said no, or the app already asked about it: nothing more to show. */
/** The user closed the login. */
const CANCELLED = 'ssh_cancelled'
const QUIET_ERRORS = [CANCELLED, 'ssh_identity_changed', 'ssh_already_connecting']

export function connectionTone(connection: Connection | undefined): DotTone {
  switch (connection?.state.kind) {
    case 'connected':
      return 'success'
    case 'connecting':
      return 'accent'
    case 'reconnecting':
      return 'warning'
    case 'disconnected':
      return connection.state.error ? 'danger' : 'off'
    default:
      return 'off'
  }
}

/** Short words for lists and the status bar; never color alone (ui-spec §7). */
export function connectionText(connection: Connection | undefined): string {
  switch (connection?.state.kind) {
    case 'connected':
      return 'connected'
    case 'connecting':
      return 'connecting…'
    case 'reconnecting':
      return 'connection lost — reconnecting'
    case 'disconnected':
      if (connection.state.error?.code === 'ssh_identity_changed') {
        return 'blocked — server identity changed'
      }
      if (connection.state.error?.code === 'ssh_login_failed') return 'login failed'
      return 'not connected'
    default:
      return ''
  }
}

/** Saved servers, connections, and the questions while connecting (workflows 06, 08). */
export class SshStore {
  hosts = $state.raw<SshHost[]>([])
  config = $state.raw<SshConfigInfo | null>(null)
  /** Questions waiting for the user; the first one is shown. */
  questions = $state.raw<SshQuestion[]>([])
  form = $state.raw<HostForm | null>(null)
  failure = $state.raw<ConnectFailure | null>(null)
  /** Waits for the user to confirm removing it. */
  removing = $state.raw<SshHost | null>(null)
  /** Waits for the user to choose. */
  stillRunning = $state.raw<StillRunning | null>(null)
  onError: (title: string, error: AppError) => void = () => {}

  /** What runs on the connected servers and isn't shown here. */
  #running = new SvelteMap<ConnectionId, RunningSession[]>()

  #connections = new SvelteMap<ConnectionId, Connection>()
  /** Waiting for a connection's "connected" message (see `#connectedState`). */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- bookkeeping, not shown
  #whenConnected = new Map<ConnectionId, (() => void)[]>()
  #tabs: TabsStore

  constructor(tabsStore: TabsStore) {
    this.#tabs = tabsStore
  }

  /** Hosts of `~/.ssh/config` that aren't saved yet. */
  readonly configHosts = $derived(
    (this.config?.hosts ?? []).filter(
      (entry) => !this.hosts.some((host) => host.name === entry.host.name),
    ),
  )

  readonly question = $derived(this.questions[0] ?? null)

  /** For the status bar: the active tab's connection, else any that is not over. */
  get shown(): Connection | undefined {
    const active = this.#tabs.active
    if (active?.server) return this.connectionOf(active)
    return [...this.#connections.values()].find((c) => c.state.kind !== 'disconnected')
  }

  connectionOf(tab: Pick<Tab, 'location'>): Connection | undefined {
    return tab.location.kind === 'remote'
      ? this.#connections.get(tab.location.connectionId)
      : undefined
  }

  /** Every connection made since the start, oldest first. */
  get connections(): Connection[] {
    return [...this.#connections.values()]
  }

  /** Oldest first. Several if the host was edited: its old tabs stay on the old server. */
  connectionsOfHost(hostId: HostId): Connection[] {
    return [...this.#connections.values()].filter((c) => c.hostId === hostId)
  }

  connectionOfHost(hostId: HostId): Connection | undefined {
    return this.connectionsOfHost(hostId).at(-1)
  }

  /** Saved hosts, then `~/.ssh/config`: an unreadable file must not hide them. */
  async load(): Promise<void> {
    await this.#try("Couldn't read the saved servers", async () => {
      this.hosts = await sshHostsList()
    })
    await this.#try("Couldn't read ~/.ssh/config", async () => {
      this.config = await sshHostsConfig()
    })
  }

  /** `ssh://state`. */
  applyState(info: ConnectionInfo): void {
    const { state } = info
    const times = this.#connections.get(info.connectionId)?.times ?? 0
    // The one the user asked for last goes to the end.
    if (state.kind === 'connecting') this.#connections.delete(info.connectionId)
    this.#connections.set(info.connectionId, {
      ...info,
      retryAt: state.kind === 'reconnecting' && state.waitMs > 0 ? Date.now() + state.waitMs : null,
      times: state.kind === 'connected' ? times + 1 : times,
    })
    if (state.kind === 'connected') {
      for (const done of this.#whenConnected.get(info.connectionId) ?? []) done()
      this.#whenConnected.delete(info.connectionId)
    }
  }

  /** After `sshConnect` answered: its "connected" message (with the helper's state) may
   * still be on the way (decision #115). Waits for it, at most `SSH_CONNECTED_WAIT_MS`. */
  #connectedState(connectionId: ConnectionId): Promise<void> {
    if (this.#connections.get(connectionId)?.state.kind === 'connected') return Promise.resolve()
    return new Promise((resolve) => {
      const waiting = this.#whenConnected.get(connectionId) ?? []
      const done = () => {
        clearTimeout(timer)
        resolve()
      }
      const timer = setTimeout(() => {
        const left = this.#whenConnected.get(connectionId)?.filter((other) => other !== done)
        if (left?.length) this.#whenConnected.set(connectionId, left)
        else this.#whenConnected.delete(connectionId)
        resolve()
      }, SSH_CONNECTED_WAIT_MS)
      this.#whenConnected.set(connectionId, [...waiting, done])
    })
  }

  /** `ssh://question`. */
  ask(question: SshQuestion): void {
    this.questions = [...this.questions, question]
  }

  /** `ssh://question-closed`, or answered. */
  closeQuestion(questionId: number): void {
    this.questions = this.questions.filter((q) => q.questionId !== questionId)
  }

  async answer(questionId: number, answer: SshAnswer): Promise<void> {
    this.closeQuestion(questionId)
    await this.#try("Couldn't send the answer", () => sshAnswer(questionId, answer))
  }

  /** Click on a host (or a recent folder there): connect if needed, then a new tab there. */
  open(host: SshHost, folder: string | null = null): Promise<void> {
    return this.#connect(host, true, undefined, folder)
  }

  /** From the bar over a terminal: its tabs continue by themselves. */
  async reconnect(connection: Connection): Promise<void> {
    if (connection.state.kind === 'reconnecting') {
      await this.#try("Couldn't reconnect", () => sshRetryNow(connection.connectionId))
      return
    }
    const host = this.hosts.find((h) => h.id === connection.hostId)
    if (host) await this.#connect(host, false, connection.connectionId)
    else {
      const message = 'This server is not saved any more.'
      this.onError("Couldn't reconnect", { code: 'ssh_host_not_found', message })
    }
  }

  /** `continues`: the connection whose tabs wait for it. An edited host gets another one;
   * those tabs stay on the old server, so a new tab opens. */
  async #connect(
    host: SshHost,
    openTab: boolean,
    continues?: ConnectionId,
    folder: string | null = null,
  ): Promise<void> {
    this.failure = null
    const before = this.connectionsOfHost(host.id).filter((c) => c.state.kind === 'connected')
    try {
      const connectionId = await sshConnect(host.id)
      const isNew = before.every((c) => c.connectionId !== connectionId)
      if (isNew) {
        await this.#connectedState(connectionId)
        await this.refreshRunning(connectionId)
      }
      if (!openTab && (!continues || continues === connectionId)) return
      const connection = this.#connections.get(connectionId)
      const sessions = this.runningOn(connectionId)
      if (isNew && connection && sessions.length > 0) {
        this.stillRunning = { connection, sessions, folder }
      } else this.#openTab(connectionId, host.name, null, folder)
    } catch (caught) {
      const error = caught as AppError
      if (error.code === 'ssh_already_connecting') this.#hurry(host, openTab, folder)
      else if (!QUIET_ERRORS.includes(error.code)) {
        this.failure = { host, error, openTab, continues, folder }
      }
    }
  }

  /** A click on a server that waits for its next try: try now, and the tab waits for it.
   * (While it connects the first time, the first click opens the tab.) */
  #hurry(host: SshHost, openTab: boolean, folder: string | null): void {
    // The newest: the one the user asked for last (an edited host has more).
    const waiting = this.connectionOfHost(host.id)
    if (waiting?.state.kind !== 'reconnecting') return
    void this.#try("Couldn't reconnect", () => sshRetryNow(waiting.connectionId))
    if (openTab) this.#openTab(waiting.connectionId, host.name, null, folder)
  }

  /**
   * Tabs of a server come back after a restart: connect, then each tab shows
   * its kept terminal if it still runs there, else a fresh shell in its folder.
   * The tabs are added at the end without taking the focus. Resolves to them
   * in order; rejects if the connection fails (the user cancelled: an empty list).
   */
  async restore(hostId: HostId, name: string, saved: RestoredServerTab[]): Promise<Tab[]> {
    let connectionId: ConnectionId
    try {
      connectionId = await sshConnect(hostId)
    } catch (caught) {
      // Only a real cancel: other errors keep the saved tabs.
      if ((caught as AppError).code === CANCELLED) return []
      throw caught
    }
    await this.#connectedState(connectionId)
    await this.refreshRunning(connectionId)
    const running = this.runningOn(connectionId)
    const tabs = saved.map((entry) => {
      const attach = running.find((s) => s.sessionId === entry.sessionId)?.sessionId ?? null
      const tab = this.#tabs.add(entry.folder, { kind: 'remote', connectionId }, name, false)
      tab.attach = attach
      return tab
    })
    const attached = (s: RunningSession) => tabs.some((tab) => tab.attach === s.sessionId)
    this.#running.set(
      connectionId,
      running.filter((s) => !attached(s)),
    )
    return tabs
  }

  #openTab(
    connectionId: ConnectionId,
    name: string,
    attach: SessionId | null = null,
    folder: string | null = null,
  ): void {
    // Before the terminal starts, which is later.
    this.#tabs.add(folder, { kind: 'remote', connectionId }, name).attach = attach
  }

  runningOn(connectionId: ConnectionId): RunningSession[] {
    return this.#running.get(connectionId) ?? []
  }

  /** Ask a server what still runs there. Errors show as an empty list: the state of the
   * connection says the rest. */
  async refreshRunning(connectionId: ConnectionId): Promise<void> {
    const connection = this.#connections.get(connectionId)
    let sessions: RunningSession[] = []
    if (connection?.state.kind === 'connected' && connection.helper.kind === 'active') {
      sessions = await sshSessions(connectionId).catch(() => [])
    }
    this.#running.set(connectionId, sessions)
  }

  /** All servers, for the hosts view. */
  async refreshAllRunning(): Promise<void> {
    await Promise.all([...this.#connections.keys()].map((id) => this.refreshRunning(id)))
  }

  /** Open running terminals in tabs. */
  openRunning(connection: ConnectionInfo, sessions: RunningSession[]): void {
    this.stillRunning = null
    const { connectionId, name } = connection
    for (const { sessionId, folder } of sessions) {
      this.#openTab(connectionId, name, sessionId, folder)
    }
    const opened = (s: RunningSession) => sessions.some((o) => o.sessionId === s.sessionId)
    this.#running.set(
      connectionId,
      this.runningOn(connectionId).filter((s) => !opened(s)),
    )
  }

  /** "Not now": the user wanted a terminal there. */
  skipRunning(): void {
    const found = this.stillRunning
    this.stillRunning = null
    if (found) {
      const { connectionId, name } = found.connection
      this.#openTab(connectionId, name, null, found.folder ?? null)
    }
  }

  async stopRunning(connection: ConnectionInfo, session: RunningSession): Promise<void> {
    const { connectionId } = connection
    const others = (list: RunningSession[]) => list.filter((s) => s.sessionId !== session.sessionId)
    await this.#try("Couldn't stop it", async () => {
      await sshSessionStop(connectionId, session.sessionId)
      this.#running.set(connectionId, others(this.runningOn(connectionId)))
      const found = this.stillRunning
      if (found?.connection.connectionId !== connectionId) return
      this.stillRunning = { ...found, sessions: others(found.sessions) }
      if (this.stillRunning.sessions.length === 0) this.skipRunning()
    })
  }

  /** "Keep terminals running…" for a server where it was not wanted before. */
  async installHelper(connection: ConnectionInfo): Promise<void> {
    await this.#try("Couldn't install the helper", () => sshInstallHelper(connection.connectionId))
    const helper = this.#connections.get(connection.connectionId)?.helper
    if (helper?.kind === 'unavailable') {
      this.onError("Couldn't install the helper", { code: 'ssh_helper', message: helper.message })
    }
  }

  async disconnect(connection: Connection): Promise<void> {
    await this.#try("Couldn't disconnect", () => sshDisconnect(connection.connectionId))
  }

  /** All connections of a host. */
  async disconnectHost(hostId: HostId): Promise<void> {
    for (const connection of this.connectionsOfHost(hostId)) {
      if (connection.state.kind !== 'disconnected') await this.disconnect(connection)
    }
  }

  async tryAgain(): Promise<void> {
    const failure = this.failure
    if (failure) {
      await this.#connect(failure.host, failure.openTab, failure.continues, failure.folder)
    }
  }

  newHost(): void {
    this.form = {
      id: null,
      name: '',
      host: '',
      port: SSH_DEFAULT_PORT,
      user: this.config?.user ?? '',
      auth: this.config?.defaultAuth ?? { kind: 'agent' },
    }
  }

  /** Edit a saved host, or a new one from `~/.ssh/config` (`saved` false). */
  editHost(host: SshHost, saved = true): void {
    this.failure = null
    this.form = { ...host, id: saved ? host.id : null }
  }

  /** Rejects with an AppError; the form shows it. */
  async save(form: HostForm, connect: boolean): Promise<void> {
    const host = await sshHostsSave(form)
    const known = this.hosts.some((h) => h.id === host.id)
    this.hosts = known
      ? this.hosts.map((h) => (h.id === host.id ? host : h))
      : [...this.hosts, host]
    this.form = null
    if (connect) void this.open(host)
  }

  /** Save all hosts of `~/.ssh/config` that can be used. One that can't be saved is
   * reported and skipped; the others are still saved. */
  async importConfig(): Promise<ImportResult> {
    const result: ImportResult = { imported: 0, skipped: 0 }
    try {
      this.config = await sshHostsConfig()
    } catch (error) {
      this.onError("Couldn't import the hosts", error as AppError)
      return result
    }
    const skipped: { name: string; error: AppError }[] = []
    for (const { host, needsProxy } of this.configHosts) {
      if (needsProxy) continue
      try {
        const saved = await sshHostsSave({ ...host, id: null })
        this.hosts = [...this.hosts, saved]
        result.imported += 1
      } catch (error) {
        skipped.push({ name: host.name, error: error as AppError })
      }
    }
    const first = skipped[0]
    if (first) {
      result.skipped = skipped.length
      const names = skipped.map((entry) => entry.name).join(', ')
      this.onError(`Couldn't import ${formatCount(skipped.length, 'server')}`, {
        code: first.error.code,
        message: `${names}: ${first.error.message}`,
      })
    }
    return result
  }

  async confirmRemove(): Promise<void> {
    const host = this.removing
    this.removing = null
    if (!host) return
    await this.#try("Couldn't remove the server", async () => {
      await sshHostsRemove(host.id)
      this.hosts = this.hosts.filter((h) => h.id !== host.id)
    })
  }

  async #try(failure: string, action: () => Promise<void>): Promise<void> {
    try {
      await action()
    } catch (error) {
      this.onError(failure, error as AppError)
    }
  }
}

export const ssh = new SshStore(tabs)
