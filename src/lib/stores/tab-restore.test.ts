import { beforeEach, describe, expect, it, vi } from 'vitest'
import { OPEN_TABS_STATE_KEY } from '../constants'
import { configGet, configSet } from '../ipc/config'
import type { ConnectionId, HostId, SessionId } from '../ipc/types'
import type { Connection, RestoredServerTab } from './ssh.svelte'
import { parseSavedTabs, TabRestore, type SavedTab } from './tab-restore.svelte'
import { TabsStore, type Tab } from './tabs.svelte'

vi.mock('../ipc/config', () => ({
  configGet: vi.fn(() => Promise.resolve(null)),
  configSet: vi.fn(() => Promise.resolve()),
}))

const HOST = 'h-prod' as HostId
const REMOTE = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const
const local = (folder: string | null, extra: Partial<SavedTab> = {}): SavedTab => ({
  name: null,
  folder,
  host: null,
  agent: null,
  ...extra,
})
const remote = (folder: string, sessionId: string | null): SavedTab => ({
  name: null,
  folder,
  host: { id: HOST, name: 'prod', sessionId: sessionId as SessionId | null },
  agent: null,
})

function setup() {
  const tabs = new TabsStore()
  const folders = {
    open: vi.fn((path: string) =>
      path === '/gone' ? Promise.reject(new Error('gone')) : Promise.resolve(path),
    ),
  }
  let finishConnect: (tabs: Tab[]) => void = () => {}
  const ssh = {
    restore: vi.fn(
      (_host: HostId, name: string, saved: RestoredServerTab[]) =>
        new Promise<Tab[]>((resolve) => {
          finishConnect = () =>
            resolve(
              saved.map((entry) => {
                const tab = tabs.add(entry.folder, REMOTE, name, false)
                tab.attach = entry.sessionId
                return tab
              }),
            )
        }),
    ),
    connectionOf: (tab: Pick<Tab, 'location'>) =>
      tab.location.kind === 'remote' ? ({ hostId: HOST } as Connection) : undefined,
  }
  const restore = new TabRestore(tabs, folders, ssh)
  const onError = vi.fn()
  restore.onError = onError
  const saved = (value: unknown) => vi.mocked(configGet).mockResolvedValueOnce(value)
  return { tabs, folders, ssh, restore, onError, saved, connect: () => finishConnect([]) }
}

const labels = (tabs: TabsStore) => tabs.tabs.map((tab) => `${tab.server ?? ''}${tab.folder}`)

describe('parseSavedTabs', () => {
  it('drops broken entries and an active index out of range', () => {
    expect(parseSavedTabs(null)).toBeNull()
    expect(parseSavedTabs({ tabs: 'x' })).toBeNull()
    expect(
      parseSavedTabs({ tabs: [local('/a'), { folder: 3 }, remote('/srv', null)], active: 5 }),
    ).toEqual({ tabs: [local('/a'), remote('/srv', null)], active: null })
    expect(parseSavedTabs({ tabs: [local('/a')], active: 0 })?.active).toBe(0)
  })
})

describe('TabRestore', () => {
  beforeEach(() => vi.clearAllMocks())

  it('snapshot: name, agent, server + kept session, active; install tabs are left out', () => {
    const { tabs, restore } = setup()
    const shop = tabs.add('/p/shop')
    tabs.rename(shop.id, 'main')
    tabs.setSession(shop.id, 's1' as SessionId)
    tabs.applyAgentState({
      sessionId: 's1' as SessionId,
      agent: 'claude',
      state: 'working',
      kind: null,
      message: null,
    })
    tabs.add('/p/x').setup = { agent: 'codex', action: 'install' }
    const server = tabs.add('/srv/www', REMOTE, 'prod')
    tabs.setSession(server.id, 's2' as SessionId, true)
    expect(restore.snapshot()).toEqual({
      tabs: [local('/p/shop', { name: 'main', agent: 'claude' }), remote('/srv/www', 's2')],
      active: 1,
    })
  })

  it('never saves before the saved tabs were read', async () => {
    vi.useFakeTimers()
    const { tabs, restore, saved } = setup()
    tabs.add('/p/new')
    restore.track()
    vi.runAllTimers()
    expect(configSet).not.toHaveBeenCalled()
    saved(null)
    expect(await restore.restore()).toBe(false)
    restore.flush()
    expect(configSet).toHaveBeenCalledWith(OPEN_TABS_STATE_KEY, {
      tabs: [local('/p/new')],
      active: 0,
    })
    vi.useRealTimers()
  })

  it('local tabs come back in order with names and agent; a gone folder is reported', async () => {
    const { tabs, restore, onError, saved } = setup()
    saved({
      tabs: [local('/p/a', { name: 'api' }), local('/gone'), local(null, { agent: 'claude' })],
      active: 2,
    })
    expect(await restore.restore()).toBe(true)
    expect(labels(tabs)).toEqual(['/p/a', 'null'])
    expect(tabs.tabs[0]?.name).toBe('api')
    expect(tabs.tabs[1]?.restored).toEqual({ agent: 'claude', attached: false })
    expect(tabs.active?.folder).toBeNull()
    expect(onError).toHaveBeenCalledWith("1 tab didn't come back", expect.anything())
  })

  it('server tabs come later, go back to their place, re-attach, and keep the focus where it is', async () => {
    const { tabs, ssh, restore, saved, connect } = setup()
    saved({
      tabs: [local('/p/a'), remote('/srv/one', 's9'), local('/p/b'), remote('/srv/two', null)],
      active: 0,
    })
    await restore.restore()
    expect(labels(tabs)).toEqual(['/p/a', '/p/b'])
    expect(ssh.restore).toHaveBeenCalledWith(HOST, 'prod', [
      { folder: '/srv/one', sessionId: 's9' },
      { folder: '/srv/two', sessionId: null },
    ])
    // Still saved while it connects.
    expect(restore.snapshot().tabs).toHaveLength(4)
    connect()
    await vi.waitFor(() =>
      expect(labels(tabs)).toEqual(['/p/a', 'prod/srv/one', '/p/b', 'prod/srv/two']),
    )
    expect(tabs.tabs[1]?.attach).toBe('s9')
    expect(tabs.tabs[1]?.restored?.attached).toBe(true)
    expect(tabs.tabs[3]?.restored?.attached).toBe(false)
    expect(tabs.active?.folder).toBe('/p/a')
    expect(restore.snapshot().tabs).toHaveLength(4)
  })

  it('a server that fails stays saved for the next start; a deleted one or a cancel is dropped', async () => {
    const { ssh, restore, onError, saved } = setup()
    ssh.restore.mockRejectedValueOnce({ code: 'ssh_auth', message: 'no' })
    saved({ tabs: [local('/p/a'), remote('/srv/one', 's9')], active: 1 })
    expect(await restore.restore()).toBe(true)
    await vi.waitFor(() =>
      expect(onError).toHaveBeenCalledWith("Couldn't reconnect to prod", {
        code: 'ssh_auth',
        message: 'no They come back at the next start if it can be reached.',
      }),
    )
    // Still saved, at its place, still the active one.
    expect(restore.snapshot()).toEqual({
      tabs: [local('/p/a'), remote('/srv/one', 's9')],
      active: 1,
    })

    for (const outcome of ['deleted', 'cancelled'] as const) {
      const next = setup()
      if (outcome === 'deleted')
        next.ssh.restore.mockRejectedValueOnce({ code: 'ssh_host_not_found', message: 'gone' })
      else next.ssh.restore.mockResolvedValueOnce([])
      next.saved({ tabs: [remote('/srv/one', null)], active: 0 })
      await next.restore.restore()
      await vi.waitFor(() => expect(next.restore.snapshot().tabs).toEqual([]))
    }
  })

  it('while a server connects, its tabs keep their place and the active one', async () => {
    const { tabs, restore, saved } = setup()
    saved({ tabs: [local('/p/a'), remote('/srv/one', null), local('/p/b')], active: 1 })
    await restore.restore()
    expect(restore.snapshot()).toEqual({
      tabs: [local('/p/a'), remote('/srv/one', null), local('/p/b')],
      active: 1,
    })
    // The user picks a tab: that one is active now.
    tabs.select(tabs.tabs[1]!.id)
    expect(restore.snapshot().active).toBe(2)
  })

  it('an unused restored bar is kept for the next start', async () => {
    const { tabs, restore, saved } = setup()
    saved({ tabs: [local('/p/a', { agent: 'claude' })], active: 0 })
    await restore.restore()
    expect(restore.snapshot().tabs[0]?.agent).toBe('claude')
    tabs.clearRestored(tabs.tabs[0]!.id)
    expect(restore.snapshot().tabs[0]?.agent).toBeNull()
  })
})
