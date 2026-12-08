import { beforeEach, describe, expect, it, vi } from 'vitest'
import { foldersOpenServer, foldersRecentServers } from '../ipc/folders'
import { sshConnect, sshFolders, sshHome, type ConnectionInfo, type SshHost } from '../ipc/ssh'
import type { AppError, ConnectionId, HostId, Location } from '../ipc/types'
import { FoldersStore } from './folders.svelte'
import { mergeRecent, ServerFoldersStore } from './server-folders.svelte'
import { SshStore } from './ssh.svelte'
import { TabsStore } from './tabs.svelte'

vi.mock('../ipc/ssh', () => ({
  sshHome: vi.fn(),
  sshFolders: vi.fn(),
  sshConnect: vi.fn(),
  sshSessions: vi.fn(() => Promise.resolve([])),
}))
vi.mock('../ipc/folders', () => ({ foldersOpenServer: vi.fn(), foldersRecentServers: vi.fn() }))

const ID = 'c1' as ConnectionId
const HOST = 'h1' as HostId
const HERE: Location = { kind: 'remote', connectionId: ID }
const PROD: ConnectionInfo = {
  connectionId: ID,
  hostId: HOST,
  name: 'prod',
  state: { kind: 'connected' },
  helper: { kind: 'active' },
}
const notFound: AppError = { code: 'fs_not_found', message: 'Not found' }

/** A server with `/home/dev/{api,app}` and `/var/www/{shop,blog}`. */
const SERVER: Record<string, string[]> = {
  '/': ['home', 'var'],
  '/home/dev': ['api', 'app'],
  '/var': ['www'],
  '/var/www': ['blog', 'shop'],
  '/var/www/shop': [],
}

const SAVED: SshHost = {
  id: HOST,
  name: 'prod',
  host: '203.0.113.10',
  port: 22,
  user: 'dev',
  auth: { kind: 'agent' },
}

function setup() {
  const tabs = new TabsStore()
  const ssh = new SshStore(tabs)
  ssh.applyState(PROD)
  ssh.hosts = [SAVED]
  const folders = new FoldersStore()
  const store = new ServerFoldersStore(tabs, ssh, folders)
  const onError = vi.fn()
  store.onError = onError
  return { tabs, ssh, folders, store, onError }
}

describe('ServerFoldersStore', () => {
  beforeEach(() => {
    vi.useRealTimers()
    vi.mocked(sshHome).mockReset().mockResolvedValue('/home/dev')
    vi.mocked(sshFolders)
      .mockReset()
      .mockImplementation(async (_id, path) => {
        const canonical = path.length > 1 ? path.replace(/\/+$/, '') : path
        const folders = SERVER[canonical]
        if (!folders) throw notFound
        return { path: canonical, folders }
      })
    vi.mocked(foldersRecentServers)
      .mockReset()
      .mockResolvedValue([
        { hostId: HOST, path: '/var/www/shop', openedAt: 1 },
        { hostId: 'other' as HostId, path: '/srv', openedAt: 1 },
      ])
    vi.mocked(foldersOpenServer)
      .mockReset()
      .mockImplementation(async (hostId, path) => [{ hostId, path, openedAt: 2 }])
  })

  it('opens in the tab folder, or the home folder, with its folders and recent ones here', async () => {
    const { store } = setup()
    await store.start({ location: HERE, folder: null })
    expect(store.picking?.host).toBe('prod')
    expect(store.input).toBe('/home/dev/')
    expect(store.shown).toEqual(['api', 'app'])
    await vi.waitFor(() =>
      expect(store.recentHere.map((item) => item.path)).toEqual(['/var/www/shop']),
    )
    await store.start({ location: HERE, folder: '/var/www' })
    expect(store.input).toBe('/var/www/')
    expect(store.listed?.folders).toEqual(['blog', 'shop'])
  })

  it('browses: into a folder, up, typing filters and lists after a pause, ~ is the server home', async () => {
    vi.useFakeTimers()
    const { store } = setup()
    await store.start({ location: HERE, folder: '/var' })
    await store.enter('www')
    expect(store.input).toBe('/var/www/')
    expect(store.shown).toEqual(['blog', 'shop'])
    store.type('/var/www/sh')
    expect(store.shown).toEqual(['shop'])
    await store.up()
    expect(store.input).toBe('/var/')
    store.type('~/')
    await vi.runAllTimersAsync()
    expect(store.listed).toMatchObject({ dir: '~/', folders: ['api', 'app'] })
    store.type('/nope/')
    await vi.runAllTimersAsync()
    expect(store.listed).toMatchObject({ folders: [], error: notFound })
  })

  it('opening makes a new server tab in the canonical folder and remembers it', async () => {
    const { tabs, store } = setup()
    await store.start({ location: HERE, folder: '/var/www' })
    store.type('/var/www/shop/')
    await store.choose()
    expect(store.picking).toBeNull()
    expect(tabs.active).toMatchObject({ folder: '/var/www/shop', location: HERE, server: 'prod' })
    expect(foldersOpenServer).toHaveBeenCalledWith(HOST, '/var/www/shop')
    expect(store.recent).toEqual([{ hostId: HOST, path: '/var/www/shop', openedAt: 2 }])
  })

  it('a folder that is not there keeps the picker open with the error', async () => {
    const { tabs, store } = setup()
    await store.start({ location: HERE, folder: null })
    await store.choose('/gone')
    expect(store.picking).not.toBeNull()
    expect(store.openError).toEqual(notFound)
    expect(tabs.tabs).toHaveLength(0)
  })

  it('"New tab here" in a server folder opens a server tab there', async () => {
    const { tabs, store } = setup()
    await store.openHere(HERE, '/var/www/blog')
    expect(tabs.active).toMatchObject({ folder: '/var/www/blog', location: HERE, server: 'prod' })
  })

  it('recent folders here and on saved servers, newest first, at most max', () => {
    const local = [
      { path: '/home/me/a', openedAt: 5 },
      { path: '/home/me/b', openedAt: 1 },
    ]
    const server = [
      { hostId: HOST, path: '/var/www/shop', openedAt: 3 },
      { hostId: 'gone' as HostId, path: '/srv', openedAt: 9 },
    ]
    const merged = mergeRecent(local, server, [SAVED], 2)
    expect(merged).toEqual([
      { kind: 'local', path: '/home/me/a', openedAt: 5 },
      { kind: 'server', host: SAVED, path: '/var/www/shop', openedAt: 3 },
    ])
    const { folders, store } = setup()
    folders.recent = local
    store.recent = server
    expect(store.recentEverywhere.map((item) => item.path)).toEqual([
      '/home/me/a',
      '/var/www/shop',
      '/home/me/b',
    ])
  })

  it('a recent server folder connects, opens a tab there and moves to the top', async () => {
    vi.mocked(sshConnect).mockResolvedValue(ID)
    const { tabs, store } = setup()
    await store.openRecent(SAVED, '/var/www/shop')
    expect(tabs.active).toMatchObject({ folder: '/var/www/shop', location: HERE, server: 'prod' })
    expect(foldersOpenServer).toHaveBeenCalledWith(HOST, '/var/www/shop')
    expect(store.homeAt(HERE)).toBeNull()
    expect(store.homeAt({ kind: 'local' })).toBeNull()
  })

  it('a server tab without a folder gets the home folder; offline it stays without one', async () => {
    const { tabs, store, onError } = setup()
    const tab = tabs.add(null, HERE, 'prod')
    await store.useHome(tab)
    expect(tabs.active?.folder).toBe('/home/dev')
    expect(store.homeOf(ID)).toBe('/home/dev')
    // A tab with a folder keeps it, and the home is known for its labels.
    const other = setup()
    const shop = other.tabs.add('/var/www/shop', HERE, 'prod')
    await other.store.useHome(shop)
    expect(other.tabs.active?.folder).toBe('/var/www/shop')
    expect(other.store.homeAt(HERE)).toBe('/home/dev')

    const fresh = setup()
    vi.mocked(sshHome).mockRejectedValue({ code: 'fs_offline', message: 'offline' })
    const waiting = fresh.tabs.add(null, HERE, 'prod')
    await fresh.store.useHome(waiting)
    expect(fresh.tabs.active?.folder).toBeNull()
    await fresh.store.start({ location: HERE, folder: null })
    expect(fresh.store.picking).toBeNull()
    expect(fresh.onError).toHaveBeenCalledWith("Couldn't open a folder on prod", expect.anything())
    expect(onError).not.toHaveBeenCalled()
  })
})
