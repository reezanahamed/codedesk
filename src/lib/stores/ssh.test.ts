import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  sshAnswer,
  sshConnect,
  sshDisconnect,
  sshHostsConfig,
  sshHostsList,
  sshHostsSave,
  sshRetryNow,
  sshSessions,
  sshSessionStop,
  type ConnectionInfo,
  type ConnectionState,
  type RunningSession,
  type SshHost,
  type SshQuestion,
} from '../ipc/ssh'
import type { AppError, ConnectionId, HostId, SessionId } from '../ipc/types'
import { connectionText, connectionTone, SshStore } from './ssh.svelte'
import { tabLabel, tabPlace, TabsStore } from './tabs.svelte'

vi.mock('../ipc/ssh', () => ({
  sshAnswer: vi.fn(() => Promise.resolve()),
  sshConnect: vi.fn(),
  sshDisconnect: vi.fn(() => Promise.resolve()),
  sshHostsConfig: vi.fn(),
  sshHostsList: vi.fn(),
  sshHostsRemove: vi.fn(() => Promise.resolve()),
  sshHostsSave: vi.fn(),
  sshInstallHelper: vi.fn(() => Promise.resolve()),
  sshRetryNow: vi.fn(() => Promise.resolve()),
  sshSessions: vi.fn(() => Promise.resolve([])),
  sshSessionStop: vi.fn(() => Promise.resolve()),
}))

const ID = 'c1' as ConnectionId
const PROD: SshHost = {
  id: 'h1' as HostId,
  name: 'prod',
  host: '203.0.113.10',
  port: 22,
  user: 'dev',
  auth: { kind: 'agent' },
}
const info = (state: ConnectionState): ConnectionInfo => ({
  connectionId: ID,
  hostId: PROD.id,
  name: PROD.name,
  state,
  helper: { kind: 'active' },
})
const fails = (code: string): AppError => ({ code, message: 'no' })
const other = (name: string): SshHost => ({ ...PROD, id: name as HostId, name })

describe('SshStore', () => {
  let tabs: TabsStore
  let ssh: SshStore
  let errors: string[]

  beforeEach(() => {
    vi.clearAllMocks()
    tabs = new TabsStore()
    ssh = new SshStore(tabs)
    errors = []
    ssh.onError = (title) => errors.push(title)
    ssh.hosts = [PROD]
    vi.mocked(sshConnect).mockImplementation(async () => {
      ssh.applyState(info({ kind: 'connected' }))
      return ID
    })
    vi.mocked(sshHostsSave).mockImplementation(async (form) => ({
      ...form,
      id: form.id ?? (`new-${form.name}` as HostId),
    }))
  })

  it('opens a tab on the server once connected', async () => {
    await ssh.open(PROD)
    const tab = tabs.active
    expect(tab?.location).toEqual({ kind: 'remote', connectionId: ID })
    expect(tab && tabLabel(tab, null)).toBe('bash · prod')
    expect(tabPlace(tab, null)).toBe('prod:~')
  })

  describe('programs that still run on the server', () => {
    const running = (id: string): RunningSession => ({
      sessionId: id as SessionId,
      folder: '/var/www/shop',
      program: 'claude',
      isShell: false,
      runningMs: 7_200_000,
      quietMs: 0,
      elsewhere: false,
    })

    beforeEach(() => {
      vi.mocked(sshSessions).mockResolvedValue([running('s1'), running('s2')])
      vi.mocked(sshConnect).mockImplementation(async () => {
        ssh.applyState(info({ kind: 'connected' }))
        return ID
      })
    })

    it('are shown before a new shell; Open all opens them', async () => {
      await ssh.open(PROD)
      expect(tabs.tabs).toHaveLength(0)
      const found = ssh.stillRunning!
      ssh.openRunning(found.connection, found.sessions)
      expect(tabs.tabs.map((tab) => tab.attach)).toEqual(['s1', 's2'])
      expect(ssh.stillRunning).toBeNull()
      expect(ssh.runningOn(ID)).toEqual([])
      // Connected already: the user wants another terminal.
      await ssh.open(PROD)
      expect(tabs.tabs).toHaveLength(3)
      expect(tabs.active?.attach).toBeNull()
    })

    it("tabs open in the folders: the program's own, or the one asked for", async () => {
      await ssh.open(PROD, '/srv/api')
      const found = ssh.stillRunning!
      ssh.openRunning(found.connection, [found.sessions[0]!])
      expect(tabs.active?.folder).toBe('/var/www/shop')
      await ssh.open(PROD, '/srv/api')
      expect(tabs.active?.folder).toBe('/srv/api')
    })

    it('Not now opens a new shell and keeps them in the list', async () => {
      await ssh.open(PROD)
      ssh.skipRunning()
      expect(tabs.active?.attach).toBeNull()
      expect(tabs.active?.folder).toBeNull()
      expect(ssh.runningOn(ID)).toHaveLength(2)
    })

    it('a new shell opens when the last one was stopped', async () => {
      await ssh.open(PROD)
      const { connection, sessions } = ssh.stillRunning!
      await ssh.stopRunning(connection, sessions[0]!)
      expect(sshSessionStop).toHaveBeenCalledWith(ID, 's1')
      expect(ssh.stillRunning?.sessions).toHaveLength(1)
      await ssh.stopRunning(connection, sessions[1]!)
      expect(ssh.stillRunning).toBeNull()
      expect(tabs.tabs).toHaveLength(1)
    })

    it('after a restart, tabs find their terminals also when "connected" comes late', async () => {
      vi.mocked(sshConnect).mockImplementation(async () => {
        setTimeout(() => ssh.applyState(info({ kind: 'connected' })), 10)
        return ID
      })
      const restored = await ssh.restore(PROD.id, PROD.name, [
        { folder: '/var/www/shop', sessionId: 's2' as SessionId },
      ])
      expect(restored.map((tab) => tab.attach)).toEqual(['s2'])
    })

    it('are not asked for without the helper', async () => {
      ssh.applyState({ ...info({ kind: 'connected' }), helper: { kind: 'declined' } })
      await ssh.refreshAllRunning()
      expect(sshSessions).not.toHaveBeenCalled()
    })
  })

  it('restoring: only a cancel means "not now"; other errors keep the saved tabs', async () => {
    vi.mocked(sshConnect).mockRejectedValue(fails('ssh_cancelled'))
    expect(await ssh.restore(PROD.id, PROD.name, [])).toEqual([])
    for (const code of ['ssh_identity_changed', 'ssh_already_connecting']) {
      vi.mocked(sshConnect).mockRejectedValue(fails(code))
      await expect(ssh.restore(PROD.id, PROD.name, [])).rejects.toMatchObject({ code })
    }
  })

  it('shows why connecting failed, but not what the user decided', async () => {
    vi.mocked(sshConnect).mockRejectedValue(fails('ssh_login_failed'))
    await ssh.open(PROD)
    expect(ssh.failure?.error.code).toBe('ssh_login_failed')
    for (const code of ['ssh_cancelled', 'ssh_identity_changed']) {
      vi.mocked(sshConnect).mockRejectedValue(fails(code))
      await ssh.tryAgain()
      expect(ssh.failure).toBeNull()
      ssh.failure = { host: PROD, error: fails('x'), openTab: true }
    }
    expect(tabs.tabs).toHaveLength(0)
    expect(errors).toEqual([])
  })

  it('follows the state of a connection', () => {
    ssh.applyState(info({ kind: 'connected' }))
    ssh.applyState(info({ kind: 'reconnecting', attempt: 1, attempts: 5, waitMs: 3000 }))
    const lost = ssh.connectionOfHost(PROD.id)
    expect(lost?.retryAt).toBeGreaterThan(Date.now())
    expect(connectionTone(lost)).toBe('warning')
    ssh.applyState(info({ kind: 'reconnecting', attempt: 1, attempts: 5, waitMs: 0 }))
    expect(ssh.connectionOfHost(PROD.id)?.retryAt).toBeNull()
    ssh.applyState(info({ kind: 'connected' }))
    expect(ssh.connectionOfHost(PROD.id)?.times).toBe(2)
    ssh.applyState(info({ kind: 'disconnected', error: fails('ssh_identity_changed') }))
    expect(connectionText(ssh.connectionOfHost(PROD.id))).toContain('blocked')
  })

  it('reconnects without a new tab, now or after giving up', async () => {
    ssh.applyState(info({ kind: 'reconnecting', attempt: 1, attempts: 5, waitMs: 3000 }))
    const connection = () => ssh.connectionOfHost(PROD.id)!
    await ssh.reconnect(connection())
    expect(sshRetryNow).toHaveBeenCalledWith(ID)
    ssh.applyState(info({ kind: 'disconnected', error: fails('ssh_unreachable') }))
    await ssh.reconnect(connection())
    expect(sshConnect).toHaveBeenCalledWith(PROD.id)
    expect(tabs.tabs).toHaveLength(0)
  })

  it('a click on a reconnecting server tries now and opens a tab that waits', async () => {
    ssh.applyState(info({ kind: 'reconnecting', attempt: 2, attempts: 5, waitMs: 10_000 }))
    vi.mocked(sshConnect).mockRejectedValue(fails('ssh_already_connecting'))
    await ssh.open(PROD, '/var/www')
    expect(sshRetryNow).toHaveBeenCalledWith(ID)
    expect(tabs.active?.location).toEqual({ kind: 'remote', connectionId: ID })
    expect(tabs.active?.folder).toBe('/var/www')
    expect(ssh.failure).toBeNull()
  })

  it('a second click while connecting the first time opens no second tab', async () => {
    ssh.applyState(info({ kind: 'connecting' }))
    vi.mocked(sshConnect).mockRejectedValue(fails('ssh_already_connecting'))
    await ssh.open(PROD)
    expect(sshRetryNow).not.toHaveBeenCalled()
    expect(tabs.tabs).toHaveLength(0)
    expect(ssh.failure).toBeNull()
  })

  it('an edited host: the newest connection is shown, Disconnect ends all', async () => {
    const NEW = 'c2' as ConnectionId
    ssh.applyState(info({ kind: 'connected' }))
    ssh.applyState({ ...info({ kind: 'connecting' }), connectionId: NEW })
    expect(ssh.connectionOfHost(PROD.id)?.connectionId).toBe(NEW)
    // Edited back: the first one is made again.
    ssh.applyState(info({ kind: 'connecting' }))
    expect(ssh.connectionOfHost(PROD.id)?.connectionId).toBe(ID)
    await ssh.disconnectHost(PROD.id)
    expect(vi.mocked(sshDisconnect).mock.calls.flat().sort()).toEqual([ID, NEW])
  })

  it('a tab of the old server does not continue on the new one', async () => {
    ssh.applyState(info({ kind: 'disconnected', error: null }))
    vi.mocked(sshConnect).mockResolvedValue('c2' as ConnectionId)
    await ssh.reconnect(ssh.connectionOfHost(PROD.id)!)
    expect(tabs.active?.location).toEqual({ kind: 'remote', connectionId: 'c2' })
  })

  it('shows one question after the other', async () => {
    const question = (questionId: number): SshQuestion => ({
      questionId,
      hostName: 'prod',
      address: 'dev@prod',
      question: { kind: 'password', again: false },
    })
    ssh.ask(question(1))
    ssh.ask(question(2))
    ssh.ask(question(3))
    await ssh.answer(1, { kind: 'no' })
    expect(sshAnswer).toHaveBeenCalledWith(1, { kind: 'no' })
    expect(ssh.question?.questionId).toBe(2)
    ssh.closeQuestion(2)
    expect(ssh.question?.questionId).toBe(3)
  })

  it('imports only new hosts that can be used', async () => {
    vi.mocked(sshHostsConfig).mockResolvedValue({
      hosts: [
        { host: other('prod'), needsProxy: false },
        { host: other('pi'), needsProxy: false },
        { host: other('inside'), needsProxy: true },
      ],
      defaultAuth: { kind: 'agent' },
      user: 'me',
    })
    expect(await ssh.importConfig()).toEqual({ imported: 1, skipped: 0 })
    expect(ssh.hosts.map((host) => host.name)).toEqual(['prod', 'pi'])
    expect(ssh.configHosts.map((entry) => entry.host.name)).toEqual(['inside'])
  })

  it('a host that cannot be saved is reported; the ones after it are still imported', async () => {
    ssh.hosts = []
    vi.mocked(sshHostsConfig).mockResolvedValue({
      hosts: [
        { host: other('bad'), needsProxy: false },
        { host: other('pi'), needsProxy: false },
      ],
      defaultAuth: { kind: 'agent' },
      user: 'me',
    })
    vi.mocked(sshHostsSave).mockRejectedValueOnce(fails('ssh_host_invalid'))
    expect(await ssh.importConfig()).toEqual({ imported: 1, skipped: 1 })
    expect(ssh.hosts.map((host) => host.name)).toEqual(['pi'])
    expect(errors).toEqual(["Couldn't import 1 server"])
  })

  it('an unreadable ~/.ssh/config does not hide the saved servers', async () => {
    vi.mocked(sshHostsList).mockResolvedValue([PROD, other('pi')])
    vi.mocked(sshHostsConfig).mockRejectedValue(fails('ssh_file'))
    await ssh.load()
    expect(ssh.hosts).toHaveLength(2)
    expect(errors).toEqual(["Couldn't read ~/.ssh/config"])
  })

  it('saves an edited host in place', async () => {
    ssh.editHost(PROD)
    await ssh.save({ ...PROD, port: 2222 }, false)
    expect(ssh.hosts).toEqual([{ ...PROD, port: 2222 }])
    expect(ssh.form).toBeNull()
    expect(sshConnect).not.toHaveBeenCalled()
  })
})
