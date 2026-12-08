import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  agentChangedBy,
  agentNotify,
  agentSignals,
  agentsInstalled,
  onAgentNotFound,
  onAgentOpen,
  onAgentState,
} from './agents'
import type { SessionId } from './types'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(() => Promise.resolve()) }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }))

const sessionId = 's' as SessionId

describe('ipc/agents', () => {
  beforeEach(() => void vi.clearAllMocks())

  it('calls the Rust commands with their argument names', async () => {
    await agentSignals(sessionId, [{ type: 'bell' }])
    await agentsInstalled()
    await agentChangedBy({ location: { kind: 'local' }, root: '/p' }, 'a.ts', 5)
    await agentNotify(sessionId, 'title', 'body')
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ['agent_signals', { sessionId, signals: [{ type: 'bell' }] }],
      ['agents_installed', undefined],
      [
        'agent_changed_by',
        { location: { kind: 'local' }, root: '/p', path: 'a.ts', modifiedMs: 5 },
      ],
      ['agent_notify', { sessionId, title: 'title', body: 'body' }],
    ])
  })

  it('passes event payloads on', async () => {
    const handlers = [vi.fn(), vi.fn(), vi.fn()] as const
    await onAgentState(handlers[0])
    await onAgentNotFound(handlers[1])
    await onAgentOpen(handlers[2])
    const calls = vi.mocked(listen).mock.calls
    expect(calls.map(([event]) => event)).toEqual([
      'agent://state',
      'agent://not-found',
      'agent://open',
    ])
    const payload = { sessionId, agent: 'codex' }
    for (const [event, handler] of calls) handler({ event, id: 1, payload })
    expect(handlers[0]).toHaveBeenCalledWith(payload)
    expect(handlers[1]).toHaveBeenCalledWith(payload)
    expect(handlers[2]).toHaveBeenCalledWith(sessionId)
  })
})
