import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  onSshQuestion,
  onSshQuestionClosed,
  onSshState,
  SSH_QUESTION_CLOSED_EVENT,
  SSH_QUESTION_EVENT,
  SSH_STATE_EVENT,
  sshAnswer,
  sshConnect,
  sshDisconnect,
  sshHostsConfig,
  sshHostsList,
  sshHostsRemove,
  sshHostsSave,
  sshRetryNow,
} from './ssh'
import type { ConnectionId, HostId } from './types'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

const hostId = 'h1' as HostId
const connectionId = 'c1' as ConnectionId

describe('ipc/ssh', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset().mockResolvedValue(null)
    vi.mocked(listen).mockReset()
  })

  it('calls the Rust commands with their argument names', async () => {
    const host = {
      id: null,
      name: 'prod',
      host: 'example.com',
      port: 22,
      user: 'dev',
      auth: { kind: 'agent' },
    } as const
    const answer = { kind: 'secret', text: 'x', remember: false } as const
    await sshHostsList()
    await sshHostsConfig()
    await sshHostsSave(host)
    await sshHostsRemove(hostId)
    await sshConnect(hostId)
    await sshDisconnect(connectionId)
    await sshRetryNow(connectionId)
    await sshAnswer(7, answer)
    expect(vi.mocked(invoke).mock.calls.map(([name, args]) => [name, args])).toEqual([
      ['ssh_hosts_list', undefined],
      ['ssh_hosts_config', undefined],
      ['ssh_hosts_save', { host }],
      ['ssh_hosts_remove', { hostId }],
      ['ssh_connect', { hostId }],
      ['ssh_disconnect', { connectionId }],
      ['ssh_retry_now', { connectionId }],
      ['ssh_answer', { questionId: 7, answer }],
    ])
  })

  it('passes on the payload of each event', async () => {
    const heard: unknown[] = []
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      handler({ event, id: 1, payload: event } as never)
      return () => {}
    })
    await onSshState((payload) => heard.push(payload))
    await onSshQuestion((payload) => heard.push(payload))
    await onSshQuestionClosed((payload) => heard.push(payload))
    expect(heard).toEqual([SSH_STATE_EVENT, SSH_QUESTION_EVENT, SSH_QUESTION_CLOSED_EVENT])
  })
})
