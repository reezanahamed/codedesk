import { pickFolder } from '../ipc/dialog'
import { UNKNOWN_PROGRAM_LABEL } from '../constants'
import { ptyDetach, ptyForeground } from '../ipc/pty'
import type { AppError, SessionId, TabId } from '../ipc/types'
import { folders, type FoldersStore } from './folders.svelte'
import { serverFolders, type ServerFoldersStore } from './server-folders.svelte'
import { settings } from './settings.svelte'
import { tabs, type TabsStore } from './tabs.svelte'

/** Title of the system folder picker. */
export const PICK_FOLDER_TITLE = 'Open folder in a new tab'

/** A close that waits for the user to confirm (a program is still running). */
export interface PendingClose {
  tabId: TabId
  /** The running program, e.g. `claude`. */
  program: string
  /** It can stay in the background on the server (screen 24). */
  canKeep: boolean
}

/**
 * What the user does with tabs (workflows 01 + 02): open here / in a folder,
 * close safely, reopen the last folder at start. Used by shortcuts, the + menu,
 * the welcome screen and the tab bar.
 */
export class TabActions {
  /** Shown as the close-tab confirmation dialog while set. */
  pendingClose = $state<PendingClose | null>(null)
  /** An action failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}

  #tabs: TabsStore
  #folders: FoldersStore
  #serverFolders: ServerFoldersStore
  /** Settings → Shell → "New tab opens in the current folder". */
  #sameFolder: () => boolean

  constructor(
    tabsStore: TabsStore,
    foldersStore: FoldersStore,
    serverFoldersStore: ServerFoldersStore,
    sameFolder: () => boolean = () => true,
  ) {
    this.#tabs = tabsStore
    this.#folders = foldersStore
    this.#serverFolders = serverFoldersStore
    this.#sameFolder = sameFolder
  }

  /**
   * The folder "New tab here" uses: the active tab's, or none (home) when the
   * setting is off. The tab's place (computer or server) stays the same.
   */
  hereFolder(): string | null {
    const active = this.#tabs.showWelcome ? null : this.#tabs.active
    return this.#sameFolder() ? (active?.folder ?? null) : null
  }

  /** Open a tab in `folder` (checked + recorded as recent), or without a folder. */
  async open(folder: string | null): Promise<void> {
    if (folder === null) {
      this.#tabs.add(null)
      return
    }
    try {
      this.#tabs.add(await this.#folders.open(folder))
    } catch (error) {
      this.onError("Couldn't open the folder", error as AppError)
    }
  }

  /** `+` / `Ctrl+Shift+T`: a new tab in the current tab's folder. */
  newTabHere(): Promise<void> {
    const active = this.#tabs.showWelcome ? null : this.#tabs.active
    const folder = this.hereFolder()
    if (active?.server) {
      this.#tabs.add(folder, active.location, active.server)
      return Promise.resolve()
    }
    return this.open(folder)
  }

  /** `Ctrl+Shift+O`: pick a folder (on the tab's server, if it has one), open a tab there. */
  async newTabInFolder(): Promise<void> {
    const active = this.#tabs.showWelcome ? null : this.#tabs.active
    if (active?.server) {
      await this.#serverFolders.start(active)
      return
    }
    // A local tab here (a server's folder means nothing on this computer).
    const startIn = active?.folder ?? this.#folders.home ?? undefined
    let folder: string | null
    try {
      folder = await pickFolder(PICK_FOLDER_TITLE, startIn)
    } catch (error) {
      this.onError("Couldn't show the folder picker", error as AppError)
      return
    }
    if (folder !== null) await this.open(folder)
  }

  /** A tab's shell started: remember its session, get its label right away. */
  sessionStarted(tabId: TabId, sessionId: SessionId, keepRunning = false): void {
    this.#tabs.setSession(tabId, sessionId, keepRunning)
    const tab = this.#tabs.get(tabId)
    if (tab?.server) void this.#serverFolders.useHome(tab)
    ptyForeground(sessionId)
      .then((process) => this.#tabs.applyForeground({ sessionId, process }))
      // The shell may already be gone; the exit handling covers that.
      .catch(() => {})
  }

  /** Close a tab, but ask first if a program (not just the shell) is running. */
  async requestClose(tabId: TabId): Promise<void> {
    const tab = this.#tabs.get(tabId)
    if (!tab) return
    let running = tab.busy ? tab.program : null
    if (tab.sessionId) {
      // Ask fresh: the last event may be up to one poll interval old.
      try {
        const process = await ptyForeground(tab.sessionId)
        running = process && !process.isShell ? process.name : null
        // On a server without the helper only a reporting agent is known.
        if (tab.server && !tab.keepRunning) running = tab.agent
        // Not known: rather ask than stop something.
        else if (tab.keepRunning && !process) running = tab.agent ?? UNKNOWN_PROGRAM_LABEL
        // The install script runs in place of the shell.
        if (tab.setup && tab.state === 'working') running = tab.setup.agent
      } catch {
        running = null // The session has ended: nothing to lose.
      }
    }
    if (running) this.pendingClose = { tabId, program: running, canKeep: tab.keepRunning }
    else this.#tabs.close(tabId)
  }

  /** `Ctrl+Shift+W`: close the active tab (not while the welcome screen shows). */
  closeActive(): Promise<void> {
    if (this.#tabs.settingsActive && !this.#tabs.showWelcome) {
      this.#tabs.closeSettings()
      return Promise.resolve()
    }
    const active = this.#tabs.active
    if (!active || this.#tabs.showWelcome) return Promise.resolve()
    return this.requestClose(active.id)
  }

  confirmClose(): void {
    const pending = this.pendingClose
    this.pendingClose = null
    if (pending) this.#tabs.close(pending.tabId)
  }

  /** Close the tab, but its program runs on (on the server). */
  async keepAndClose(): Promise<void> {
    const pending = this.pendingClose
    this.pendingClose = null
    const tab = pending && this.#tabs.get(pending.tabId)
    if (!tab?.sessionId) return
    try {
      await ptyDetach(tab.sessionId)
      this.#tabs.close(tab.id)
    } catch (error) {
      // Closing would stop it.
      this.onError("Couldn't keep it running", error as AppError)
    }
  }

  cancelClose(): void {
    this.pendingClose = null
  }

  /**
   * At start: reopen the last folder (decision #30). First launch, or the last
   * folder is gone → no tab, so the welcome screen shows.
   */
  async startup(): Promise<void> {
    try {
      const last = await this.#folders.last()
      if (last !== null) await this.open(last)
    } catch (error) {
      this.onError("Couldn't reopen the last folder", error as AppError)
    }
  }
}

export const tabActions = new TabActions(
  tabs,
  folders,
  serverFolders,
  () => settings.value.shell.newTabSameFolder,
)
