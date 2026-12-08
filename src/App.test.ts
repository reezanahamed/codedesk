import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  agentNotify,
  agentsInstalled,
  onAgentNotFound,
  onAgentOpen,
  onAgentState,
  type AgentNotFound,
  type AgentStateChange,
} from './lib/ipc/agents'
import { configGet, configSet } from './lib/ipc/config'
import { OPEN_TABS_STATE_KEY } from './lib/constants'
import { pickFolder } from './lib/ipc/dialog'
import { foldersLast, foldersOpen, foldersRecent } from './lib/ipc/folders'
import { copyText } from './lib/ipc/clipboard'
import {
  fsFindFiles,
  fsListDir,
  fsReadFile,
  fsWatch,
  onFsChanged,
  type DirListing,
  type FileContent,
  type FsChanged,
} from './lib/ipc/fs'
import { gitStatus, onGitStatus, type GitStatus, type GitStatusChanged } from './lib/ipc/git'
import { onPtyForeground, ptyForeground, ptySpawn, type PtyForeground } from './lib/ipc/pty'
import { sshHome, sshRoundTrip } from './lib/ipc/ssh'
import { closeWindow, destroyWindow, onWindowCloseRequested } from './lib/ipc/window'
import type { ConnectionId, HostId, SessionId, WatchId } from './lib/ipc/types'
import { onUsageUpdated, usageConnectClaude, usageGet, type AgentUsage } from './lib/ipc/usage'
import { closeApp } from './lib/stores/close-app.svelte'
import { files } from './lib/stores/files.svelte'
import { folders } from './lib/stores/folders.svelte'
import { layout } from './lib/stores/layout.svelte'
import { ssh } from './lib/stores/ssh.svelte'
import { tabActions } from './lib/stores/tab-actions.svelte'
import { settings, withSetting } from './lib/stores/settings.svelte'
import { tabs } from './lib/stores/tabs.svelte'
import { usage } from './lib/stores/usage.svelte'
import { viewer } from './lib/stores/viewer.svelte'
import { FakeRenderer } from './features/terminal/renderer/fake-renderer'
import App from './App.svelte'

const HOME = '/home/me'
const SHOP = `${HOME}/projects/shop`
const API = `${HOME}/projects/api-server`
const SESSION_IDS = Array.from(
  { length: 9 },
  (_, i) => `aaaaaaaa-0000-4000-8000-00000000000${i + 1}` as SessionId,
)
const BASH = { pid: 1, name: 'bash', isShell: true }
let emitForeground: (change: PtyForeground) => void = () => {}
let emitAgentState: (change: AgentStateChange) => void = () => {}
let emitNotFound: (found: AgentNotFound) => void = () => {}
let emitAgentOpen: (sessionId: SessionId) => void = () => {}
let emitUsage: (usage: AgentUsage[]) => void = () => {}
let emitFsChanged: (change: FsChanged) => void = () => {}
let emitGitStatus: (change: GitStatusChanged) => void = () => {}
/** Fake disk: folder → relative dir → listing. */
let disk: Record<string, Record<string, DirListing>> = {}
/** Fake file contents by relative path. */
let contents: Record<string, FileContent> = {}
const textOf = (text: string): FileContent => ({
  kind: 'text',
  text,
  lossy: false,
  truncated: false,
})
const watchIdOf = (root: string) => `watch:${root}` as WatchId
const CLAUDE_OFF: AgentUsage = {
  agent: 'claude',
  connected: false,
  sessionInfo: false,
  windows: [],
  updatedAtMs: null,
}
const NO_REPO: GitStatus = { repo: false, branch: null, marks: {}, ignored: [], truncated: false }

vi.mock('./lib/ipc/agents', () => ({
  agentSignals: vi.fn(() => Promise.resolve()),
  agentChangedBy: vi.fn(() => Promise.resolve([])),
  agentNotify: vi.fn(() => Promise.resolve()),
  agentsInstalled: vi.fn(),
  agentContinueCommand: vi.fn(() => Promise.resolve('claude --continue')),
  onAgentState: vi.fn(),
  onAgentNotFound: vi.fn(),
  onAgentOpen: vi.fn(),
}))
vi.mock('./lib/ipc/usage', () => ({
  usageGet: vi.fn(),
  usageConnectClaude: vi.fn(),
  usageDisconnectClaude: vi.fn(),
  onUsageUpdated: vi.fn(),
  usageSessions: vi.fn(() => Promise.resolve([])),
  usageContext: vi.fn(),
  onUsageSessions: vi.fn(() => Promise.resolve(() => {})),
}))
vi.mock('./lib/ipc/ssh', () => ({
  sshHostsList: vi.fn(() => Promise.resolve([])),
  sshHostsConfig: vi.fn(() =>
    Promise.resolve({ hosts: [], defaultAuth: { kind: 'agent' }, user: 'me' }),
  ),
  sshHostsSave: vi.fn(),
  sshConnect: vi.fn(),
  sshHome: vi.fn(),
  sshRoundTrip: vi.fn(),
  onSshState: vi.fn(() => Promise.resolve(() => {})),
  onSshQuestion: vi.fn(() => Promise.resolve(() => {})),
  onSshQuestionClosed: vi.fn(() => Promise.resolve(() => {})),
}))
vi.mock('./lib/ipc/config', () => ({ configGet: vi.fn(), configSet: vi.fn() }))
vi.mock('./lib/ipc/settings', async (original) => {
  const real = await original<typeof import('./lib/ipc/settings')>()
  return {
    ...real,
    settingsGet: vi.fn(() =>
      Promise.resolve({
        settings: real.DEFAULT_SETTINGS,
        warnings: [],
        path: '/cfg/settings.json',
      }),
    ),
    settingsSet: vi.fn(),
    settingsChoices: vi.fn(() => Promise.resolve({ fonts: [], shells: [], loginShell: null })),
    onSettingsChanged: vi.fn(() => Promise.resolve(() => {})),
  }
})
vi.mock('./lib/ipc/app', () => ({
  appHomeDir: vi.fn(() => Promise.resolve('/home/me')),
  appVersion: vi.fn(() => Promise.resolve('1.0.0')),
}))
vi.mock('./lib/ipc/dialog', () => ({ pickFolder: vi.fn() }))
vi.mock('./lib/ipc/folders', () => ({
  foldersRecent: vi.fn(),
  foldersOpen: vi.fn(),
  foldersLast: vi.fn(),
  foldersSetLast: vi.fn(() => Promise.resolve()),
  foldersRecentServers: vi.fn(() => Promise.resolve([])),
  foldersOpenServer: vi.fn(),
}))
// jsdom can't run xterm.js (no canvas): use the test renderer and a fake PTY.
vi.mock('./features/terminal/renderer/xterm-renderer', async () => ({
  XtermRenderer: (await import('./features/terminal/renderer/fake-renderer')).FakeRenderer,
}))
vi.mock('./lib/ipc/pty', () => ({
  ptySpawn: vi.fn(),
  ptyWrite: vi.fn(() => Promise.resolve()),
  ptyResize: vi.fn(() => Promise.resolve()),
  ptyAck: vi.fn(() => Promise.resolve()),
  ptyKill: vi.fn(() => Promise.resolve()),
  ptyForeground: vi.fn(),
  onPtyExit: vi.fn(() => Promise.resolve(() => {})),
  onPtyForeground: vi.fn(),
}))
vi.mock('./lib/ipc/fs', () => ({
  fsWatch: vi.fn(),
  fsWatchDirs: vi.fn(() => Promise.resolve()),
  fsUnwatch: vi.fn(() => Promise.resolve()),
  fsListDir: vi.fn(),
  fsReveal: vi.fn(() => Promise.resolve()),
  fsReadFile: vi.fn(),
  fsReadImage: vi.fn(),
  fsOpenExternal: vi.fn(() => Promise.resolve()),
  fsFindFiles: vi.fn(),
  onFsChanged: vi.fn(),
}))
vi.mock('./lib/ipc/git', () => ({ gitStatus: vi.fn(), onGitStatus: vi.fn() }))
vi.mock('./lib/ipc/clipboard', () => ({
  copyText: vi.fn(() => Promise.resolve()),
  pasteText: vi.fn(() => Promise.resolve('')),
}))
vi.mock('./lib/ipc/window', () => ({
  minimizeWindow: vi.fn(() => Promise.resolve()),
  toggleMaximizeWindow: vi.fn(() => Promise.resolve()),
  isWindowMaximized: vi.fn(() => Promise.resolve(false)),
  closeWindow: vi.fn(() => Promise.resolve()),
  destroyWindow: vi.fn(() => Promise.resolve()),
  onWindowCloseRequested: vi.fn(() => Promise.resolve(() => {})),
}))

/** Render and wait until start-up (layout, folders, last folder) has finished. */
async function renderApp() {
  const result = render(App)
  await vi.waitFor(() => expect(foldersLast).toHaveBeenCalled())
  await new Promise((resolve) => setTimeout(resolve))
  return result
}

const ctrlShift = (code: string) =>
  fireEvent.keyDown(document.body, { code, ctrlKey: true, shiftKey: true })

describe('App', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    for (const tab of [...tabs.tabs]) tabs.close(tab.id)
    tabs.closeWelcome()
    tabActions.cancelClose()
    closeApp.cancel()
    folders.recent = []
    layout.sidebarVisible = true
    layout.viewerVisible = true
    vi.mocked(configGet).mockResolvedValue(null)
    vi.mocked(configSet).mockResolvedValue()
    vi.mocked(foldersLast).mockResolvedValue(SHOP)
    vi.mocked(foldersRecent).mockResolvedValue([{ path: SHOP, openedAt: Date.now() }])
    vi.mocked(foldersOpen).mockImplementation(async (path) => ({
      path,
      recent: [{ path, openedAt: Date.now() }],
    }))
    let next = 0
    vi.mocked(ptySpawn).mockImplementation(async () => SESSION_IDS[next++]!)
    vi.mocked(ptyForeground).mockResolvedValue(BASH)
    vi.mocked(onPtyForeground).mockImplementation(async (handler) => {
      emitForeground = handler
      return () => {}
    })
    vi.mocked(onAgentState).mockImplementation(async (handler) => {
      emitAgentState = handler
      return () => {}
    })
    vi.mocked(onAgentNotFound).mockImplementation(async (handler) => {
      emitNotFound = handler
      return () => {}
    })
    vi.mocked(onAgentOpen).mockImplementation(async (handler) => {
      emitAgentOpen = handler
      return () => {}
    })
    usage.asking = false
    vi.mocked(configSet).mockResolvedValue()
    vi.mocked(usageGet).mockResolvedValue([CLAUDE_OFF])
    vi.mocked(onUsageUpdated).mockImplementation(async (handler) => {
      emitUsage = handler
      return () => {}
    })
    vi.mocked(agentsInstalled).mockResolvedValue([
      { id: 'claude', installed: true, version: '2.1.334', missing: null },
      { id: 'codex', installed: false, version: null, missing: null },
      {
        id: 'gemini',
        installed: false,
        version: null,
        missing: { label: 'Node.js 20 or newer', url: 'https://nodejs.org/en/download' },
      },
    ])
    files.sync([])
    disk = {
      [SHOP]: {
        '': {
          entries: [
            { name: 'src', kind: 'dir' },
            { name: 'README.md', kind: 'file' },
          ],
        },
        src: { entries: [{ name: 'auth.ts', kind: 'file' }] },
      },
      [API]: { '': { entries: [{ name: 'main.go', kind: 'file' }] } },
    }
    vi.mocked(fsWatch).mockImplementation(async ({ root }) => ({
      watchId: watchIdOf(root),
      root,
      watchError: null,
      listing: null,
    }))
    vi.mocked(fsListDir).mockImplementation(async ({ root }, path) => {
      const listing = disk[root]?.[path]
      if (!listing) throw { code: 'fs_not_found', message: 'gone' }
      return listing
    })
    contents = { 'README.md': textOf('# Shop\nhello'), 'src/auth.ts': textOf('one\ntwo\nthree') }
    vi.mocked(fsReadFile).mockImplementation(async (_root, path) => {
      const content = contents[path]
      if (!content) throw { code: 'fs_not_found', message: "the file or folder doesn't exist" }
      return { version: { size: 12, modifiedMs: 1 }, content }
    })
    vi.mocked(fsFindFiles).mockImplementation(async (_root, paths) =>
      paths.map((path) => (contents[path] ? path : null)),
    )
    vi.mocked(gitStatus).mockImplementation(async ({ root }) =>
      root === SHOP ? { ...NO_REPO, repo: true, branch: 'main' } : NO_REPO,
    )
    vi.mocked(onFsChanged).mockImplementation(async (handler) => {
      emitFsChanged = handler
      return () => {}
    })
    vi.mocked(onGitStatus).mockImplementation(async (handler) => {
      emitGitStatus = handler
      return () => {}
    })
  })

  it('first launch shows the welcome screen without a Recent list', async () => {
    vi.mocked(foldersLast).mockResolvedValue(null)
    vi.mocked(foldersRecent).mockResolvedValue([])
    await renderApp()
    expect(screen.getByRole('button', { name: /Open folder/ })).toBeInTheDocument()
    expect(screen.queryByText('Recent')).toBeNull()
    expect(screen.queryByRole('tab')).toBeNull()
  })

  it('"Connect to server" works without a tab, and there is a way back', async () => {
    vi.mocked(foldersLast).mockResolvedValue(null)
    await renderApp()
    await fireEvent.click(screen.getByRole('button', { name: /Connect to server/ }))
    expect(await screen.findByText('No servers yet')).toBeInTheDocument()
    expect(screen.getByText('No terminal open')).toBeInTheDocument()
    expect(ptySpawn).not.toHaveBeenCalled()
    await fireEvent.click(screen.getByRole('button', { name: /Back to the start screen/ }))
    expect(screen.getByRole('button', { name: /Open folder/ })).toBeInTheDocument()
  })

  it('reopens the last folder at start (decision #30)', async () => {
    await renderApp()
    const tab = await screen.findByRole('tab', { name: /bash · shop/ })
    expect(tab).toHaveAttribute('aria-selected', 'true')
    expect(ptySpawn).toHaveBeenCalledWith(expect.objectContaining({ cwd: SHOP }))
    expect(screen.getByRole('complementary', { name: 'Sidebar' })).toBeInTheDocument()
    expect(screen.getByText('~/projects/shop', { selector: '.statusbar *' })).toBeInTheDocument()
  })

  it('Ctrl+, and the gear open the settings tab; Ctrl+Shift+W closes it, not the terminal', async () => {
    await renderApp()
    const terminal = await screen.findByRole('tab', { name: /bash · shop/ })
    await fireEvent.keyDown(document.body, { code: 'Comma', ctrlKey: true })
    const settingsTab = await screen.findByRole('tab', { name: /^settings/ })
    expect(settingsTab).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { name: 'Terminal' })).toBeInTheDocument()
    await fireEvent.click(terminal)
    expect(terminal).toHaveAttribute('aria-selected', 'true')
    expect(screen.queryByRole('heading', { name: 'Terminal' })).not.toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: /^Settings/ }))
    expect(settingsTab).toHaveAttribute('aria-selected', 'true')
    await ctrlShift('KeyW')
    await vi.waitFor(() => expect(screen.getAllByRole('tab')).toHaveLength(1))
    expect(terminal).toHaveAttribute('aria-selected', 'true')
  })

  it('the usage panel follows Settings → Agents → Show usage panel', async () => {
    await renderApp()
    expect(screen.getByRole('region', { name: 'Usage limits' })).toBeInTheDocument()
    const off = withSetting(settings.value, 'agents.usagePanel', false)
    settings.apply({ settings: off, warnings: [], path: '/cfg/settings.json' })
    await vi.waitFor(() =>
      expect(screen.queryByRole('region', { name: 'Usage limits' })).not.toBeInTheDocument(),
    )
    const on = withSetting(settings.value, 'agents.usagePanel', true)
    settings.apply({ settings: on, warnings: [], path: '/cfg/settings.json' })
    expect(await screen.findByRole('region', { name: 'Usage limits' })).toBeInTheDocument()
  })

  it('a server folder: host:folder label, green path, files of the server, time to it', async () => {
    vi.mocked(sshHome).mockResolvedValue('/home/dev')
    vi.mocked(sshRoundTrip).mockResolvedValue(24)
    await renderApp()
    const remote = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const
    ssh.applyState({
      connectionId: remote.connectionId,
      hostId: 'h1' as HostId,
      name: 'prod',
      state: { kind: 'connected' },
      helper: { kind: 'active' },
    })
    tabs.add('/var/www/shop', remote, 'prod')
    expect(await screen.findByRole('tab', { name: /bash · prod:shop/ })).toBeInTheDocument()
    expect(screen.getByText('prod:/var/www/shop', { selector: '.root' })).toHaveClass('remote')
    expect(screen.getByText('prod:/var/www/shop', { selector: '.statusbar *' })).toBeInTheDocument()
    expect(fsWatch).toHaveBeenCalledWith({ location: remote, root: '/var/www/shop' })
    await vi.waitFor(() =>
      expect(screen.getByText(/SSH: prod\s+connected\s·\s24 ms/)).toBeInTheDocument(),
    )
  })

  it('labels follow the foreground program', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    const sessionId = tabs.active!.sessionId!
    emitForeground({ sessionId, process: { pid: 9, name: 'claude', isShell: false } })
    expect(await screen.findByRole('tab', { name: /claude · shop/ })).toBeInTheDocument()
    emitForeground({ sessionId, process: BASH })
    expect(await screen.findByRole('tab', { name: /bash · shop/ })).toBeInTheDocument()
  })

  it('asks to connect Claude usage the first time claude runs, then shows the limits', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    const working = { state: 'working', kind: null, message: null } as const
    const sessionId = tabs.active!.sessionId!
    emitAgentState({ ...working, sessionId, agent: 'codex' })
    expect(usage.asking).toBe(false)
    emitAgentState({ ...working, sessionId, agent: 'claude' })
    const dialog = await screen.findByRole('dialog', {
      name: "Show Claude's limits, model and context?",
    })
    expect(dialog).toHaveTextContent('~/.claude/settings.json')
    vi.mocked(usageConnectClaude).mockResolvedValue([{ ...CLAUDE_OFF, connected: true }])
    await fireEvent.click(screen.getByRole('button', { name: 'Connect' }))
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(screen.getByText(/No numbers yet/)).toBeInTheDocument()
    emitUsage([
      {
        ...CLAUDE_OFF,
        connected: true,
        windows: [{ minutes: 300, usedPercent: 72, resetsAtMs: null }],
        updatedAtMs: Date.now(),
      },
    ])
    expect(await screen.findByText('72%')).toBeInTheDocument()
  })

  it('every icon button has an accessible name', async () => {
    await renderApp()
    for (const button of screen.getAllByRole('button')) {
      const name = button.getAttribute('aria-label') ?? button.textContent?.trim()
      expect(name, button.outerHTML).toBeTruthy()
    }
  })

  it('Ctrl+Shift+B toggles the sidebar and Ctrl+Shift+\\ the viewer; plain Ctrl+B does nothing', async () => {
    await renderApp()
    await fireEvent.keyDown(document.body, { code: 'KeyB', ctrlKey: true })
    expect(screen.getByRole('complementary', { name: 'Sidebar' })).toBeInTheDocument()
    await ctrlShift('KeyB')
    expect(screen.queryByRole('complementary', { name: 'Sidebar' })).not.toBeInTheDocument()
    await fireEvent.keyDown(document.body, {
      code: 'Backslash',
      key: '|',
      ctrlKey: true,
      shiftKey: true,
    })
    expect(screen.queryByRole('region', { name: 'Viewer' })).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Show viewer' })).toBeInTheDocument()
  })

  it('the logo in the title bar opens the welcome screen with recent folders', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    await fireEvent.click(screen.getByRole('button', { name: 'CodeDesk: welcome screen' }))
    expect(screen.getByRole('button', { name: /Just a terminal/ })).toBeInTheDocument()
    expect(screen.getByText('Recent')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /~\/projects\/shop/ })).toBeInTheDocument()
  })

  it('"Back to your tabs" leaves the welcome screen and focuses the terminal', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    await fireEvent.click(screen.getByRole('button', { name: 'CodeDesk: welcome screen' }))
    const before = FakeRenderer.last!.focused
    await fireEvent.click(screen.getByRole('button', { name: /Back to your tabs/ }))
    expect(screen.queryByRole('button', { name: /Just a terminal/ })).toBeNull()
    expect(screen.getAllByRole('tab')).toHaveLength(1)
    await vi.waitFor(() => expect(FakeRenderer.last!.focused).toBeGreaterThan(before))
  })

  it('the first launch has no Back button', async () => {
    vi.mocked(foldersLast).mockResolvedValue(null)
    await renderApp()
    expect(screen.queryByRole('button', { name: /Back to your tabs/ })).toBeNull()
  })

  it('"Just a terminal" opens a tab without a folder (screen 11)', async () => {
    vi.mocked(foldersLast).mockResolvedValue(null)
    await renderApp()
    await fireEvent.click(screen.getByRole('button', { name: /Just a terminal/ }))
    expect(await screen.findByRole('tab', { name: /bash · ~/ })).toHaveAttribute(
      'aria-selected',
      'true',
    )
    expect(screen.getByText('No folder in this tab')).toBeInTheDocument()
  })

  it('+ menu: "New tab here" uses the current folder', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    await fireEvent.click(screen.getByRole('button', { name: 'New tab' }))
    expect(screen.getByRole('menuitem', { name: /New tab in folder/ })).toBeInTheDocument()
    expect(screen.getByRole('menuitem', { name: '~/projects/shop' })).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('menuitem', { name: /New tab here/ }))
    await vi.waitFor(() => expect(screen.getAllByRole('tab')).toHaveLength(2))
    expect(tabs.tabs.map((t) => t.folder)).toEqual([SHOP, SHOP])
  })

  it('Ctrl+Shift+O opens a tab in a picked folder; Ctrl+Shift+W closes; last close shows welcome', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    vi.mocked(pickFolder).mockResolvedValue(API)
    await ctrlShift('KeyO')
    expect(await screen.findByRole('tab', { name: /bash · api-server/ })).toHaveAttribute(
      'aria-selected',
      'true',
    )
    await ctrlShift('KeyW')
    await vi.waitFor(() => expect(screen.getAllByRole('tab')).toHaveLength(1))
    await ctrlShift('KeyW')
    expect(await screen.findByRole('button', { name: /Open folder/ })).toBeInTheDocument()
  })

  it('closing a tab with a running program asks first', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    vi.mocked(ptyForeground).mockResolvedValue({ pid: 9, name: 'claude', isShell: false })
    await ctrlShift('KeyW')
    const dialog = await screen.findByRole('alertdialog', { name: 'Close this tab?' })
    expect(dialog).toHaveTextContent('claude is still running')
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(screen.getAllByRole('tab')).toHaveLength(1)
    await ctrlShift('KeyW')
    await fireEvent.click(await screen.findByRole('button', { name: 'Close tab' }))
    expect(screen.queryByRole('tab')).toBeNull()
  })

  it('saved tabs come back at start instead of the last folder', async () => {
    vi.mocked(configGet).mockImplementation(async (key) =>
      key === OPEN_TABS_STATE_KEY
        ? {
            tabs: [
              { name: null, folder: '/p/api', host: null, agent: null },
              { name: 'main', folder: SHOP, host: null, agent: 'claude' },
            ],
            active: 1,
          }
        : null,
    )
    render(App)
    expect(await screen.findByRole('tab', { name: /main/ })).toHaveAttribute(
      'aria-selected',
      'true',
    )
    expect(screen.getAllByRole('tab')).toHaveLength(2)
    expect(foldersLast).not.toHaveBeenCalled()
    // claude ran in the active tab: screen 7.
    expect(await screen.findByText('claude --continue')).toBeInTheDocument()
  })

  it('closing the app: Ctrl+Shift+Q asks the window; running agents are listed first', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    await ctrlShift('KeyQ')
    expect(closeWindow).toHaveBeenCalledOnce()
    const keepOpen = vi.mocked(onWindowCloseRequested).mock.calls[0]![0]
    expect(keepOpen()).toBe(false)
    emitForeground({
      sessionId: tabs.active!.sessionId!,
      process: { pid: 9, name: 'claude', isShell: false },
    })
    expect(keepOpen()).toBe(true)
    const dialog = await screen.findByRole('alertdialog', { name: 'Close CodeDesk?' })
    expect(dialog).toHaveTextContent('claude · shop')
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(keepOpen()).toBe(true)
    await fireEvent.click(await screen.findByRole('button', { name: 'Close anyway' }))
    expect(destroyWindow).toHaveBeenCalledOnce()
  })

  it('Alt+N and Ctrl+Tab switch tabs, each tab keeps its own terminal', async () => {
    await renderApp()
    await screen.findByRole('tab', { name: /bash · shop/ })
    await tabActions.open(API)
    await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalledTimes(2))
    await fireEvent.keyDown(document.body, { code: 'Digit1', altKey: true })
    expect(tabs.active?.folder).toBe(SHOP)
    await fireEvent.keyDown(document.body, { code: 'Tab', ctrlKey: true })
    expect(tabs.active?.folder).toBe(API)
    const terminals = document.querySelectorAll('.terminal')
    expect(terminals).toHaveLength(2)
    expect([...terminals].filter((t) => !(t as HTMLElement).hidden)).toHaveLength(1)
  })

  it('double-click renames a tab; an empty name goes back to the automatic label', async () => {
    await renderApp()
    const tab = await screen.findByRole('tab', { name: /bash · shop/ })
    await fireEvent.dblClick(tab)
    const input = screen.getByRole('textbox', { name: /Rename tab/ })
    await fireEvent.input(input, { target: { value: 'frontend' } })
    await fireEvent.keyDown(input, { key: 'Enter' })
    expect(await screen.findByRole('tab', { name: /frontend/ })).toBeInTheDocument()
    await fireEvent.dblClick(screen.getByRole('tab', { name: /frontend/ }))
    const again = screen.getByRole('textbox', { name: /Rename tab/ })
    await fireEvent.input(again, { target: { value: '' } })
    await fireEvent.keyDown(again, { key: 'Enter' })
    expect(await screen.findByRole('tab', { name: /bash · shop/ })).toBeInTheDocument()
  })

  describe('agents', () => {
    const needs = (sessionId: SessionId): AgentStateChange => ({
      sessionId,
      agent: 'claude',
      state: 'needs',
      kind: 'permission',
      message: 'Allow running "go test"?',
    })
    const statusBar = () => document.querySelector('.statusbar')

    /** Two tabs: shop in the background, api-server in front. */
    async function twoTabs() {
      await renderApp()
      await screen.findByRole('tab', { name: /bash · shop/ })
      const shop = tabs.active!
      await tabActions.open(API)
      await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalledTimes(2))
      await vi.waitFor(() => expect(tabs.active?.program).toBe('bash'))
      emitForeground({
        sessionId: shop.sessionId!,
        process: { pid: 9, name: 'claude', isShell: false },
      })
      return { shop: shop.sessionId!, api: tabs.active!.sessionId! }
    }

    it('a popup shows for another tab that needs you; a click goes there', async () => {
      const { shop } = await twoTabs()
      emitAgentState({ ...needs(shop), state: 'working', kind: null, message: null })
      await vi.waitFor(() => expect(statusBar()).toHaveTextContent('1 working'))
      emitAgentState(needs(shop))
      const popup = await screen.findByRole('button', { name: /claude · shop needs you/ })
      expect(popup).toHaveTextContent('Allow running "go test"?')
      expect(statusBar()).toHaveTextContent('0 working 1 needs you')
      expect(screen.getByRole('tab', { name: /claude · shop/ })).toHaveTextContent('needs you')
      await fireEvent.click(popup)
      expect(tabs.active?.folder).toBe(SHOP)
      expect(screen.queryByText('Click to go to the tab →')).toBeNull()
    })

    it('no popup for the tab you look at, but one while the welcome screen covers it', async () => {
      const { api } = await twoTabs()
      emitAgentState(needs(api))
      await vi.waitFor(() => expect(statusBar()).toHaveTextContent('1 needs you'))
      expect(screen.queryByText('Click to go to the tab →')).toBeNull()
      tabs.openWelcome()
      await fireEvent.click(await screen.findByText('Click to go to the tab →'))
      expect(tabs.showWelcome).toBe(false)
    })

    it('a closed popup comes back only for the next question', async () => {
      const { shop } = await twoTabs()
      emitAgentState(needs(shop))
      await fireEvent.click(await screen.findByRole('button', { name: 'Close popup' }))
      expect(screen.queryByText('Click to go to the tab →')).toBeNull()
      emitAgentState({ ...needs(shop), message: null, kind: 'question' })
      expect(await screen.findByText('Waiting for your answer')).toBeInTheDocument()
    })

    it('window in the background: a system notification; a click on it opens the tab', async () => {
      const { shop } = await twoTabs()
      await fireEvent.focus(window)
      emitAgentState(needs(shop))
      expect(agentNotify).not.toHaveBeenCalled()
      emitAgentState({ ...needs(shop), state: 'working' })
      await fireEvent.blur(window)
      emitAgentState(needs(shop))
      expect(agentNotify).toHaveBeenCalledExactlyOnceWith(
        shop,
        'claude · shop needs you',
        'Allow running "go test"?',
      )
      emitAgentOpen(shop)
      expect(tabs.active?.folder).toBe(SHOP)
    })

    it('welcome lists the agents; Install opens a tab that runs it, then the list refreshes', async () => {
      vi.mocked(foldersLast).mockResolvedValue(null)
      await renderApp()
      const list = screen.getByRole('region', { name: 'Agents' })
      await vi.waitFor(() => expect(list).toHaveTextContent('✓ installed · v2.1.334'))
      expect(list).toHaveTextContent('not installed · needs Node.js 20 or newer')
      expect(screen.getAllByRole('button', { name: 'Check for updates' })).toHaveLength(1)
      await fireEvent.click(screen.getByRole('button', { name: 'Install' }))
      await screen.findByRole('tab', { name: /install · codex/ })
      await vi.waitFor(() =>
        expect(ptySpawn).toHaveBeenCalledExactlyOnceWith(
          expect.objectContaining({ setup: { agent: 'codex', action: 'install' } }),
        ),
      )
      await vi.waitFor(() => expect(tabs.active?.sessionId).toBeTruthy())
      const sessionId = tabs.active!.sessionId!
      const progress = { sessionId, agent: 'install', kind: null, message: null }
      emitAgentState({ ...progress, state: 'working' })
      await ctrlShift('KeyW')
      expect(await screen.findByRole('alertdialog')).toHaveTextContent('is still running')
      await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
      expect(agentsInstalled).toHaveBeenCalledTimes(1)
      emitAgentState({ ...progress, state: 'done' })
      expect(agentsInstalled).toHaveBeenCalledTimes(2)
    })

    it('"command not found" shows a bar: dismiss, or install in a new tab', async () => {
      const { api } = await twoTabs()
      emitNotFound({ sessionId: api, agent: 'gemini' })
      expect(await screen.findByText(/is not installed on this computer/)).toBeInTheDocument()
      await fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
      expect(screen.queryByText(/is not installed on this computer/)).toBeNull()
      emitNotFound({ sessionId: api, agent: 'gemini' })
      await fireEvent.click(await screen.findByRole('button', { name: 'Install gemini' }))
      expect(await screen.findByRole('tab', { name: /install · gemini/ })).toBeInTheDocument()
      expect(screen.queryByText(/is not installed on this computer/)).toBeNull()
    })
  })

  describe('viewer', () => {
    const panel = () => screen.findByRole('region', { name: 'Viewer' })

    it('starts empty and remembers the file of each folder', async () => {
      await renderApp()
      await screen.findByRole('treeitem', { name: /README\.md/ })
      expect(await panel()).toHaveTextContent('No file open')
      await viewer.open({ location: { kind: 'local' }, root: SHOP }, 'README.md')
      await tabActions.open(API)
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('No file open'))
      tabs.selectIndex(0)
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('# Shop'))
    })

    it('updates when an agent writes the open file', async () => {
      await renderApp()
      await fireEvent.click(await screen.findByRole('treeitem', { name: /README\.md/ }))
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('hello'))
      contents['README.md'] = textOf('# Shop\nhello again')
      emitFsChanged({
        watchId: watchIdOf(SHOP),
        dirs: [],
        contentDirs: [''],
        rescan: false,
        watchError: null,
      })
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('hello again'))
    })

    it('a path in terminal output opens at its line', async () => {
      await renderApp()
      await screen.findByRole('treeitem', { name: /README\.md/ })
      const { fileLinks } = FakeRenderer.last!.callbacks
      expect(await fileLinks?.find(['src/auth.ts', 'nope.ts'])).toEqual(['src/auth.ts', null])
      fileLinks?.open('src/auth.ts', 2, null)
      await vi.waitFor(() =>
        expect(document.querySelector('.cm-target-line')).toHaveTextContent('two'),
      )
    })

    it('a deleted file shows an error, and comes back', async () => {
      await renderApp()
      await fireEvent.click(await screen.findByRole('treeitem', { name: /README\.md/ }))
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('hello'))
      const change = {
        watchId: watchIdOf(SHOP),
        dirs: [''],
        contentDirs: [],
        rescan: false,
        watchError: null,
      }
      delete contents['README.md']
      emitFsChanged(change)
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent("Can't show this file"))
      contents['README.md'] = textOf('back')
      emitFsChanged(change)
      await vi.waitFor(async () => expect(await panel()).toHaveTextContent('back'))
    })
  })

  describe('file panel', () => {
    const tree = () => screen.findByRole('tree', { name: 'Files' })

    it('shows the active tab folder (style C) and the git branch', async () => {
      await renderApp()
      await tree()
      expect(await screen.findByRole('treeitem', { name: /src\// })).toBeInTheDocument()
      expect(screen.getByRole('treeitem', { name: /README\.md/ })).toBeInTheDocument()
      expect(await screen.findByText('main', { selector: '.statusbar *' })).toBeInTheDocument()
    })

    it('expands folders; switching tabs switches the tree and keeps its state', async () => {
      await renderApp()
      await fireEvent.click(await screen.findByRole('treeitem', { name: /src\// }))
      expect(await screen.findByRole('treeitem', { name: /auth\.ts/ })).toBeInTheDocument()

      await tabActions.open(API)
      expect(await screen.findByRole('treeitem', { name: /main\.go/ })).toBeInTheDocument()
      expect(screen.queryByRole('treeitem', { name: /auth\.ts/ })).toBeNull()
      expect(screen.queryByText('main', { selector: '.statusbar *' })).toBeNull()

      tabs.selectIndex(0)
      expect(await screen.findByRole('treeitem', { name: /auth\.ts/ })).toBeInTheDocument()
      expect(fsWatch).toHaveBeenCalledTimes(2)
    })

    it('a file made in the terminal appears with its M mark', async () => {
      await renderApp()
      await screen.findByRole('treeitem', { name: /README\.md/ })
      const shop = disk[SHOP] as Record<string, DirListing>
      shop[''] = { entries: [...(shop['']?.entries ?? []), { name: 'notes.txt', kind: 'file' }] }
      emitFsChanged({
        watchId: watchIdOf(SHOP),
        dirs: [''],
        contentDirs: [],
        rescan: false,
        watchError: null,
      })
      emitGitStatus({
        watchId: watchIdOf(SHOP),
        status: {
          ...NO_REPO,
          repo: true,
          branch: 'main',
          marks: { 'notes.txt': 'U', 'README.md': 'M' },
        },
      })
      const row = await screen.findByRole('treeitem', { name: /notes\.txt/ })
      expect(row).toHaveTextContent('U')
      expect(screen.getByRole('treeitem', { name: /README\.md/ })).toHaveTextContent('M')
    })

    it('clicking a file opens it in the viewer, also when the viewer was closed', async () => {
      layout.viewerVisible = false
      await renderApp()
      await fireEvent.click(await screen.findByRole('treeitem', { name: /README\.md/ }))
      const panel = await screen.findByRole('region', { name: 'Viewer' })
      await vi.waitFor(() => expect(panel).toHaveTextContent('# Shop'))
      expect(panel).toHaveTextContent('read-only')
    })

    it('context menu copies the relative path', async () => {
      await renderApp()
      const row = await screen.findByRole('treeitem', { name: /README\.md/ })
      await fireEvent.contextMenu(row, { clientX: 5, clientY: 5 })
      await fireEvent.click(screen.getByRole('menuitem', { name: 'Copy relative path' }))
      expect(copyText).toHaveBeenCalledWith('README.md')
      expect(screen.queryByRole('menu', { name: 'File actions' })).toBeNull()
    })

    it('the context menu of a row near the bottom stays inside the window', async () => {
      const menuHeight = 120
      const rect = vi
        .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
        .mockReturnValue({ height: menuHeight } as DOMRect)
      await renderApp()
      const row = await screen.findByRole('treeitem', { name: /README\.md/ })
      await fireEvent.contextMenu(row, { clientX: 5, clientY: window.innerHeight - 10 })
      const anchor = screen.getByRole('menu', { name: 'File actions' }).parentElement
      await vi.waitFor(() => expect(anchor?.style.top).toBe(`${window.innerHeight - menuHeight}px`))
      rect.mockRestore()
    })

    it('a tab without a folder shows "No folder in this tab"', async () => {
      vi.mocked(foldersLast).mockResolvedValue(null)
      await renderApp()
      await tabActions.open(null)
      expect(await screen.findByText('No folder in this tab')).toBeInTheDocument()
    })
  })
})
