import { fireEvent, render, screen, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  sshAnswer,
  sshConnect,
  sshHostsSave,
  sshSessionStop,
  type Question,
} from '../../lib/ipc/ssh'
import type { ConnectionId, HostId, SessionId } from '../../lib/ipc/types'
import { ssh } from '../../lib/stores/ssh.svelte'
import HostsView from './HostsView.svelte'
import SshDialogs from './SshDialogs.svelte'

vi.mock('../../lib/ipc/ssh', () => ({
  sshAnswer: vi.fn(() => Promise.resolve()),
  sshConnect: vi.fn(),
  sshHostsSave: vi.fn(),
  sshSessions: vi.fn(() => Promise.resolve([])),
  sshSessionStop: vi.fn(() => Promise.resolve()),
}))

const click = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))

function ask(question: Question) {
  render(SshDialogs)
  ssh.ask({ questionId: 7, hostName: 'prod', address: 'dev@prod', question })
}

describe('SSH dialogs', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    ssh.questions = []
    ssh.hosts = []
    ssh.form = null
    ssh.failure = null
    ssh.stillRunning = null
  })

  it('trusts a new server only after a click; Cancel has the focus', async () => {
    ask({ kind: 'trustHost', key: { algorithm: 'ssh-ed25519', fingerprint: 'SHA256:abc' } })
    await screen.findByText('SHA256:abc')
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Cancel' }))
    await click('Trust & connect')
    expect(sshAnswer).toHaveBeenCalledWith(7, { kind: 'yes' })
  })

  it('asks before the helper is installed', async () => {
    ask({ kind: 'installHelper', bytes: 790_000 })
    expect(await screen.findByText(/0\.8 MB/)).toBeTruthy()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Not now' }))
    await click('Install')
    expect(sshAnswer).toHaveBeenCalledWith(7, { kind: 'yes' })
  })

  it('lists what still runs; Stop needs a second click', async () => {
    const connection = {
      connectionId: 'c' as ConnectionId,
      hostId: 'h' as HostId,
      name: 'prod',
      state: { kind: 'connected' },
      helper: { kind: 'active' },
    } as const
    const session = {
      sessionId: 's' as SessionId,
      folder: '/var/www/shop',
      program: 'claude',
      isShell: false,
      runningMs: 7_200_000,
      quietMs: 20 * 60_000,
      elsewhere: false,
    }
    ssh.stillRunning = { connection, sessions: [session] }
    render(SshDialogs)
    expect(screen.getByText('claude · prod:shop')).toBeTruthy()
    expect(screen.getByText('/var/www/shop · quiet for 20 min · running 2 h')).toBeTruthy()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Not now' }))
    await click('Stop')
    expect(sshSessionStop).not.toHaveBeenCalled()
    await click('Really stop?')
    expect(sshSessionStop).toHaveBeenCalledWith('c', 's')
  })

  it('replaces a changed key only after a second confirmation', async () => {
    const key = (fingerprint: string) => ({ algorithm: 'ssh-ed25519', fingerprint })
    ask({ kind: 'identityChanged', saved: [key('SHA256:old')], now: key('SHA256:new') })
    await screen.findByText(/connection was blocked/)
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close' }))
    await click(/Update the key/)
    expect(sshAnswer).not.toHaveBeenCalled()
    await click('Replace key & connect')
    expect(sshAnswer).toHaveBeenCalledWith(7, { kind: 'yes' })
  })

  it('warns about a changed key also when the old one is saved twice', async () => {
    const key = { algorithm: 'ssh-ed25519', fingerprint: 'SHA256:old' }
    ask({
      kind: 'identityChanged',
      saved: [key, { ...key }],
      now: { ...key, fingerprint: 'SHA256:new' },
    })
    expect(await screen.findByText(/connection was blocked/)).toBeTruthy()
  })

  it('Escape keeps a changed server blocked', async () => {
    const key = { algorithm: 'ssh-ed25519', fingerprint: 'SHA256:x' }
    ask({ kind: 'identityChanged', saved: [key], now: key })
    await fireEvent.keyDown(await screen.findByRole('alertdialog'), { key: 'Escape' })
    expect(sshAnswer).toHaveBeenCalledWith(7, { kind: 'no' })
  })

  it('sends a password with Enter; codes are never remembered', async () => {
    ask({ kind: 'password', again: false })
    const field = await screen.findByLabelText<HTMLInputElement>('Password')
    expect(field.type).toBe('password')
    await fireEvent.input(field, { target: { value: 'pw' } })
    await fireEvent.keyDown(field, { key: 'Enter' })
    expect(sshAnswer).toHaveBeenCalledWith(7, { kind: 'secret', text: 'pw', remember: true })
    ssh.ask({
      questionId: 8,
      hostName: 'prod',
      address: 'dev@prod',
      question: { kind: 'server', text: 'Code:', echo: false },
    })
    const code = await screen.findByLabelText<HTMLInputElement>('Code:')
    expect(code.value).toBe('')
    expect(screen.queryByRole('checkbox')).toBeNull()
    await click('Connect')
    expect(sshAnswer).toHaveBeenLastCalledWith(8, { kind: 'secret', text: '', remember: false })
  })

  it('after a wrong passphrase the next one is still remembered', async () => {
    const passphrase = (questionId: number, again: boolean) =>
      ssh.ask({
        questionId,
        hostName: 'prod',
        address: 'dev@prod',
        question: { kind: 'passphrase', path: '~/.ssh/k', again },
      })
    render(SshDialogs)
    for (const [id, again, text] of [
      [1, false, 'wrong'],
      [2, true, 'right'],
    ] as const) {
      passphrase(id, again)
      const field = await screen.findByLabelText<HTMLInputElement>('Passphrase')
      expect(field.value).toBe('')
      expect(screen.getByRole<HTMLInputElement>('checkbox').checked).toBe(true)
      expect(screen.queryByRole('alert') !== null).toBe(again)
      await fireEvent.input(field, { target: { value: text } })
      await click('Unlock & connect')
      expect(sshAnswer).toHaveBeenLastCalledWith(id, { kind: 'secret', text, remember: true })
    }
  })

  it('adds a host from the empty list and shows errors in the form', async () => {
    render(HostsView)
    render(SshDialogs)
    expect(screen.getByText('No servers yet')).toBeTruthy()
    await click('+ Add host')
    await fireEvent.input(screen.getByLabelText('Host'), { target: { value: 'example.com' } })
    await fireEvent.input(screen.getByLabelText('Port'), { target: { value: '99999' } })
    await fireEvent.click(screen.getByLabelText('Password'))
    await click('Save')
    expect(screen.getByRole('alert').textContent).toContain('Port')
    expect(sshHostsSave).not.toHaveBeenCalled()
    await fireEvent.input(screen.getByLabelText('Port'), { target: { value: '2222' } })
    vi.mocked(sshHostsSave).mockImplementation(async (form) => ({ ...form, id: 'h' as HostId }))
    await click('Save')
    expect(vi.mocked(sshHostsSave).mock.calls[0]?.[0]).toMatchObject({
      id: null,
      name: 'example.com',
      port: 2222,
      auth: { kind: 'password' },
    })
    expect(await screen.findByTitle('New terminal on example.com')).toBeTruthy()
  })

  it('a question of another connection keeps the text typed in Add host', async () => {
    render(SshDialogs)
    ssh.form = { id: null, name: '', host: '', port: 22, user: 'me', auth: { kind: 'agent' } }
    await fireEvent.input(await screen.findByLabelText('Host'), { target: { value: 'pi.lan' } })
    ssh.ask({
      questionId: 9,
      hostName: 'prod',
      address: 'dev@prod',
      question: { kind: 'password', again: false },
    })
    const dialogs = await vi.waitFor(() => {
      const all = screen.getAllByRole('dialog')
      expect(all).toHaveLength(2)
      return all
    })
    await fireEvent.click(within(dialogs[1]!).getByRole('button', { name: 'Cancel' }))
    expect(sshAnswer).toHaveBeenCalledWith(9, { kind: 'no' })
    await vi.waitFor(() => expect(screen.queryAllByRole('dialog')).toHaveLength(1))
    expect(screen.getByLabelText<HTMLInputElement>('Host').value).toBe('pi.lan')
  })

  it('a failed login says why and can be tried again', async () => {
    render(SshDialogs)
    const host = {
      id: 'h' as HostId,
      name: 'prod',
      host: 'prod',
      port: 22,
      user: 'dev',
      auth: { kind: 'key', path: '~/.ssh/k' } as const,
    }
    const error = { code: 'ssh_login_failed', message: 'Permission denied (publickey)' }
    vi.mocked(sshConnect).mockRejectedValue(error)
    await ssh.open(host)
    expect(await screen.findByText('Permission denied (publickey)')).toBeTruthy()
    await click('Try again')
    expect(sshConnect).toHaveBeenCalledTimes(2)
    await click('Edit host')
    expect(await screen.findByText('Edit SSH host')).toBeTruthy()
  })
})
