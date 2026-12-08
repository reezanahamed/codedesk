import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pickFolder } from '../ipc/dialog'
import { foldersLast, foldersOpen } from '../ipc/folders'
import { ptyDetach, ptyForeground } from '../ipc/pty'
import type { ConnectionId, SessionId } from '../ipc/types'
import { FoldersStore } from './folders.svelte'
import { ServerFoldersStore } from './server-folders.svelte'
import { SshStore } from './ssh.svelte'
import { PICK_FOLDER_TITLE, TabActions } from './tab-actions.svelte'
import { TabsStore } from './tabs.svelte'

vi.mock('../ipc/dialog', () => ({ pickFolder: vi.fn() }))
vi.mock('../ipc/pty', () => ({ ptyDetach: vi.fn(), ptyForeground: vi.fn() }))
vi.mock('../ipc/folders', () => ({
  foldersOpen: vi.fn(),
  foldersLast: vi.fn(),
  foldersRecent: vi.fn(),
  foldersSetLast: vi.fn(),
}))
vi.mock('../ipc/app', () => ({ appHomeDir: vi.fn() }))

const sid = '00000000-0000-4000-8000-000000000001' as SessionId
const shell = { pid: 1, name: 'bash', isShell: true }
const claude = { pid: 2, name: 'claude', isShell: false }

function setup(sameFolder = true) {
  const tabs = new TabsStore()
  const folders = new FoldersStore()
  folders.home = '/home/me'
  const serverFolders = new ServerFoldersStore(tabs, new SshStore(tabs), folders)
  const actions = new TabActions(tabs, folders, serverFolders, () => sameFolder)
  const onError = vi.fn()
  actions.onError = onError
  return { tabs, folders, serverFolders, actions, onError }
}

describe('TabActions', () => {
  beforeEach(() => {
    vi.mocked(pickFolder).mockReset()
    vi.mocked(ptyForeground).mockReset()
    vi.mocked(foldersLast).mockReset()
    vi.mocked(foldersOpen)
      .mockReset()
      .mockImplementation(async (path) => ({
        path: path.replace(/\/\.$/, ''),
        recent: [{ path, openedAt: 1 }],
      }))
  })

  it('open() records the folder and uses the canonical path; no folder skips Rust', async () => {
    const { tabs, folders, actions } = setup()
    await actions.open('/p/shop/.')
    expect(tabs.active?.folder).toBe('/p/shop')
    expect(folders.recent).toHaveLength(1)
    await actions.open(null)
    expect(tabs.active?.folder).toBeNull()
    expect(foldersOpen).toHaveBeenCalledTimes(1)
  })

  it('open() of a missing folder shows an error and adds no tab', async () => {
    const { tabs, actions, onError } = setup()
    vi.mocked(foldersOpen).mockRejectedValue({ code: 'config_not_a_folder', message: 'gone' })
    await actions.open('/gone')
    expect(tabs.tabs).toHaveLength(0)
    expect(onError).toHaveBeenCalledWith("Couldn't open the folder", expect.anything())
  })

  it('newTabHere uses the current tab folder; from the welcome screen it is a plain terminal', async () => {
    const { tabs, actions } = setup()
    await actions.newTabHere()
    expect(tabs.active?.folder).toBeNull()
    await actions.open('/p/api')
    await actions.newTabHere()
    expect(tabs.tabs.map((t) => t.folder)).toEqual([null, '/p/api', '/p/api'])
    tabs.openWelcome()
    await actions.newTabHere()
    expect(tabs.active?.folder).toBeNull()
  })

  it('with "same folder" off, new tab here opens home on the same computer or server', async () => {
    const { tabs, actions } = setup(false)
    await actions.open('/p/api')
    await actions.newTabHere()
    expect(tabs.active?.folder).toBeNull()
    const remote = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const
    tabs.add('/var/www', remote, 'prod')
    expect(actions.hereFolder()).toBeNull()
    await actions.newTabHere()
    expect(tabs.active).toMatchObject({ folder: null, location: remote, server: 'prod' })
  })

  it('on a server tab: new tab here keeps the folder, Ctrl+Shift+O opens the server picker', async () => {
    const { tabs, serverFolders, actions } = setup()
    const start = vi.spyOn(serverFolders, 'start').mockResolvedValue()
    const remote = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const
    tabs.add('/var/www', remote, 'prod')
    await actions.newTabHere()
    expect(tabs.active).toMatchObject({ folder: '/var/www', location: remote, server: 'prod' })
    await actions.newTabInFolder()
    expect(start).toHaveBeenCalledWith(tabs.active)
    expect(pickFolder).not.toHaveBeenCalled()

    // From the welcome screen: this computer's picker, at home, not at `/var/www`.
    tabs.openWelcome()
    vi.mocked(pickFolder).mockResolvedValueOnce(null)
    await actions.newTabInFolder()
    expect(pickFolder).toHaveBeenLastCalledWith(PICK_FOLDER_TITLE, '/home/me')
  })

  it('newTabInFolder opens the picker at the current folder; cancel does nothing', async () => {
    const { tabs, actions } = setup()
    vi.mocked(pickFolder).mockResolvedValueOnce(null)
    await actions.newTabInFolder()
    expect(pickFolder).toHaveBeenLastCalledWith(PICK_FOLDER_TITLE, '/home/me')
    expect(tabs.tabs).toHaveLength(0)

    vi.mocked(pickFolder).mockResolvedValueOnce('/p/shop')
    await actions.newTabInFolder()
    expect(tabs.active?.folder).toBe('/p/shop')

    vi.mocked(pickFolder).mockResolvedValueOnce('/p/api')
    await actions.newTabInFolder()
    expect(pickFolder).toHaveBeenLastCalledWith(PICK_FOLDER_TITLE, '/p/shop')
    expect(tabs.tabs.map((t) => t.folder)).toEqual(['/p/shop', '/p/api'])
  })

  it('closes right away at a shell prompt', async () => {
    const { tabs, actions } = setup()
    const tab = tabs.add('/a')
    tabs.setSession(tab.id, sid)
    vi.mocked(ptyForeground).mockResolvedValue(shell)
    await actions.requestClose(tab.id)
    expect(tabs.tabs).toHaveLength(0)
    expect(actions.pendingClose).toBeNull()
  })

  it('asks first while a program runs; cancel keeps, confirm closes', async () => {
    const { tabs, actions } = setup()
    const tab = tabs.add('/a')
    tabs.setSession(tab.id, sid)
    vi.mocked(ptyForeground).mockResolvedValue(claude)
    await actions.requestClose(tab.id)
    expect(actions.pendingClose).toEqual({ tabId: tab.id, program: 'claude', canKeep: false })
    actions.cancelClose()
    expect(tabs.tabs).toHaveLength(1)
    await actions.closeActive()
    actions.confirmClose()
    expect(tabs.tabs).toHaveLength(0)
  })

  it('a server tab can be closed while its program runs on', async () => {
    const { tabs, actions, onError } = setup()
    const tab = tabs.add(null, { kind: 'remote', connectionId: 'c' as ConnectionId }, 'prod')
    tabs.setSession(tab.id, sid, true)
    vi.mocked(ptyForeground).mockResolvedValue({ ...claude, pid: null })
    await actions.requestClose(tab.id)
    expect(actions.pendingClose).toMatchObject({ program: 'claude', canKeep: true })
    vi.mocked(ptyDetach).mockRejectedValueOnce({ code: 'x', message: '' })
    await actions.keepAndClose()
    // Closing it now would stop claude.
    expect(tabs.tabs).toHaveLength(1)
    expect(onError).toHaveBeenCalled()
    // What runs is not known: asks, too.
    vi.mocked(ptyForeground).mockResolvedValue(null)
    await actions.requestClose(tab.id)
    vi.mocked(ptyDetach).mockResolvedValue()
    await actions.keepAndClose()
    expect(ptyDetach).toHaveBeenCalledWith(sid)
    expect(tabs.tabs).toHaveLength(0)
  })

  it('uses a fresh answer, not an old label, and closes ended sessions', async () => {
    const { tabs, actions } = setup()
    const tab = tabs.add('/a')
    tabs.setSession(tab.id, sid)
    tabs.applyForeground({ sessionId: sid, process: claude }) // old: claude
    vi.mocked(ptyForeground).mockRejectedValue({ code: 'pty_not_found', message: '' })
    await actions.requestClose(tab.id)
    expect(tabs.tabs).toHaveLength(0)
  })

  it('Ctrl+Shift+W does nothing while the welcome screen shows', async () => {
    const { tabs, actions } = setup()
    tabs.add('/a')
    tabs.openWelcome()
    await actions.closeActive()
    expect(tabs.tabs).toHaveLength(1)
  })

  it('sessionStarted stores the session and fetches the first label', async () => {
    const { tabs, actions } = setup()
    const tab = tabs.add('/a')
    vi.mocked(ptyForeground).mockResolvedValue(shell)
    actions.sessionStarted(tab.id, sid)
    expect(tabs.get(tab.id)?.sessionId).toBe(sid)
    await vi.waitFor(() => expect(tabs.get(tab.id)?.program).toBe('bash'))
  })

  it('startup reopens the last folder, or stays on welcome on first launch', async () => {
    const first = setup()
    vi.mocked(foldersLast).mockResolvedValueOnce(null)
    await first.actions.startup()
    expect(first.tabs.showWelcome).toBe(true)

    const again = setup()
    vi.mocked(foldersLast).mockResolvedValueOnce('/p/shop')
    await again.actions.startup()
    expect(again.tabs.active?.folder).toBe('/p/shop')
  })
})
