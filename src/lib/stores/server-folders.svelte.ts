import { SvelteMap } from 'svelte/reactivity'
import { RECENT_FOLDERS_SHOWN, SERVER_FOLDERS_LIST_DEBOUNCE_MS } from '../constants'
import {
  foldersOpenServer,
  foldersRecentServers,
  type RecentFolder,
  type RecentServerFolder,
} from '../ipc/folders'
import { sshFolders, sshHome, type SshHost } from '../ipc/ssh'
import type { AppError, ConnectionId, HostId, Location } from '../ipc/types'
import { debounce } from '../utils/debounce'
import { asDir, childDir, expandServerPath, parentDir, splitTyped } from '../utils/server-path'
import { folders, type FoldersStore } from './folders.svelte'
import { ssh, type SshStore } from './ssh.svelte'
import { tabs, type Tab, type TabsStore } from './tabs.svelte'

/** The server the picker is open for. */
export interface FolderPick {
  connectionId: ConnectionId
  hostId: HostId
  /** The host's name, for the title and the tab. */
  host: string
  /** The server's home: `~` and relative paths start there. */
  home: string
}

/** Folders of the typed folder, as last listed. */
export interface Listed {
  /** The folder as typed (with a slash at the end). */
  dir: string
  folders: string[]
  /** It couldn't be listed (not found, no permission, offline). */
  error: AppError | null
}

/** A recent folder here or on a saved server (welcome screen, + menu). */
export type RecentPlace =
  | { kind: 'local'; path: string; openedAt: number }
  | { kind: 'server'; host: SshHost; path: string; openedAt: number }

/** Recent folders here and on servers, newest first; servers that aren't saved any more are left out. */
export function mergeRecent(
  local: RecentFolder[],
  server: RecentServerFolder[],
  hosts: SshHost[],
  max: number,
): RecentPlace[] {
  const places: RecentPlace[] = local.map((item) => ({ kind: 'local', ...item }))
  for (const item of server) {
    const host = hosts.find((saved) => saved.id === item.hostId)
    if (host) places.push({ kind: 'server', host, path: item.path, openedAt: item.openedAt })
  }
  return places.sort((a, b) => b.openedAt - a.openedAt).slice(0, max)
}

/**
 * Folders on servers (workflow 07, decision #198): the "Open folder on <host>"
 * picker (screen 19), new server tabs in a folder, the recent server folders,
 * and each server's home folder.
 */
export class ServerFoldersStore {
  /** All servers, newest first. */
  recent = $state.raw<RecentServerFolder[]>([])
  /** Shown as the picker while set. */
  picking = $state.raw<FolderPick | null>(null)
  /** The path in the picker's field. */
  input = $state('')
  listed = $state.raw<Listed | null>(null)
  /** Opening the typed folder failed. */
  openError = $state.raw<AppError | null>(null)
  /** Errors for the toast helper (set by the app). */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  #ssh: SshStore
  #folders: FoldersStore
  readonly #homes = new SvelteMap<ConnectionId, string>()
  #listSeq = 0
  #listSoon = debounce(() => void this.#list(), SERVER_FOLDERS_LIST_DEBOUNCE_MS)

  constructor(tabsStore: TabsStore, sshStore: SshStore, foldersStore: FoldersStore) {
    this.#tabs = tabsStore
    this.#ssh = sshStore
    this.#folders = foldersStore
  }

  /** Recent folders here and on saved servers, newest first (welcome screen, + menu). */
  get recentEverywhere(): RecentPlace[] {
    return mergeRecent(this.#folders.recent, this.recent, this.#ssh.hosts, RECENT_FOLDERS_SHOWN)
  }

  /** The home folder at `location` (this computer's, or the server's once known). */
  homeAt(location: Location): string | null {
    return location.kind === 'local' ? this.#folders.home : this.homeOf(location.connectionId)
  }

  /** A recent server folder: connect if needed, then a new tab there. */
  async openRecent(host: SshHost, path: string): Promise<void> {
    await this.#ssh.open(host, path)
    const opened = this.#tabs.active
    if (opened?.server !== host.name || opened.folder !== path) return
    try {
      this.recent = await foldersOpenServer(host.id, path)
    } catch (error) {
      this.onError("Couldn't remember the folder", error as AppError)
    }
  }

  /** Recent folders on the picker's server. */
  readonly recentHere = $derived(this.recent.filter((item) => item.hostId === this.picking?.hostId))

  /** The listed folders that match what is typed after the last `/`. */
  readonly shown = $derived.by(() => {
    if (!this.listed) return []
    const { start } = splitTyped(this.input)
    return this.listed.folders.filter((name) => name.startsWith(start))
  })

  async load(): Promise<void> {
    this.recent = await foldersRecentServers()
  }

  /** The home folder of a connection's server, if it was asked already. */
  homeOf(connectionId: ConnectionId): string | null {
    return this.#homes.get(connectionId) ?? null
  }

  /** Ask the server for its home folder (once per connection). */
  async home(connectionId: ConnectionId): Promise<string> {
    const known = this.#homes.get(connectionId)
    if (known) return known
    const home = await sshHome(connectionId)
    this.#homes.set(connectionId, home)
    return home
  }

  /**
   * A server tab's shell started: learn the server's home folder (labels and
   * paths show `~` with it); a tab without a folder works in it.
   */
  async useHome(tab: Pick<Tab, 'id' | 'location' | 'folder'>): Promise<void> {
    if (tab.location.kind !== 'remote') return
    try {
      const home = await this.home(tab.location.connectionId)
      const now = this.#tabs.get(tab.id)
      if (now && now.folder === null) now.folder = home
    } catch {
      // Offline: no files shown; the next start tries again.
    }
  }

  /** `Ctrl+Shift+O` on a server tab: the picker, starting in the tab's folder. */
  async start(tab: Pick<Tab, 'location' | 'folder'>): Promise<void> {
    const connection = this.#ssh.connectionOf(tab)
    if (!connection) return
    let home: string
    try {
      home = await this.home(connection.connectionId)
    } catch (error) {
      this.onError(`Couldn't open a folder on ${connection.name}`, error as AppError)
      return
    }
    this.picking = {
      connectionId: connection.connectionId,
      hostId: connection.hostId,
      host: connection.name,
      home,
    }
    this.openError = null
    this.listed = null
    this.input = asDir(tab.folder ?? home)
    void this.load().catch(() => {})
    await this.#list()
  }

  cancel(): void {
    this.#listSoon.cancel()
    this.picking = null
  }

  /** The field changed: list its folder once typing stops. */
  type(value: string): void {
    this.input = value
    this.openError = null
    this.#listSoon()
  }

  /** Into a listed folder. */
  enter(name: string): Promise<void> {
    if (!this.listed) return Promise.resolve()
    return this.#goTo(childDir(this.listed.dir, name))
  }

  /** One folder up. */
  up(): Promise<void> {
    return this.#goTo(parentDir(splitTyped(this.#typed()).dir))
  }

  /** Open a new server tab in `path` (default: the typed one). */
  async choose(path?: string): Promise<void> {
    const pick = this.picking
    if (!pick) return
    try {
      const found = await sshFolders(pick.connectionId, path ?? this.#typed())
      if (this.picking !== pick) return
      this.picking = null
      await this.#openTab(pick, { kind: 'remote', connectionId: pick.connectionId }, found.path)
    } catch (error) {
      if (this.picking === pick) this.openError = error as AppError
    }
  }

  /** "New tab here" in the file panel of a server folder (`path` is checked there). */
  async openHere(location: Location, path: string): Promise<void> {
    const connection = this.#ssh.connectionOf({ location })
    if (!connection) return
    await this.#openTab({ hostId: connection.hostId, host: connection.name }, location, path)
  }

  async #openTab(
    pick: Pick<FolderPick, 'hostId' | 'host'>,
    location: Location,
    path: string,
  ): Promise<void> {
    this.#tabs.add(path, location, pick.host)
    try {
      this.recent = await foldersOpenServer(pick.hostId, path)
    } catch (error) {
      this.onError("Couldn't remember the folder", error as AppError)
    }
  }

  #goTo(dir: string): Promise<void> {
    this.#listSoon.cancel()
    this.input = dir
    this.openError = null
    return this.#list()
  }

  /** The typed path, absolute. */
  #typed(): string {
    return this.picking ? expandServerPath(this.input, this.picking.home) : this.input
  }

  async #list(): Promise<void> {
    const pick = this.picking
    if (!pick) return
    const { dir } = splitTyped(this.input)
    if (this.listed?.dir === dir && !this.listed.error) return
    const request = ++this.#listSeq
    const absolute = expandServerPath(dir, pick.home)
    let listed: Listed
    try {
      const found = await sshFolders(pick.connectionId, absolute)
      listed = { dir, folders: found.folders, error: null }
    } catch (error) {
      listed = { dir, folders: [], error: error as AppError }
    }
    if (request === this.#listSeq && this.picking === pick) this.listed = listed
  }
}

export const serverFolders = new ServerFoldersStore(tabs, ssh, folders)
