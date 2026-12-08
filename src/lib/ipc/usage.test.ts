import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { expect, it, vi } from 'vitest'
import type { SessionId } from './types'
import {
  onUsageSessions,
  onUsageUpdated,
  usageConnectClaude,
  usageContext,
  usageDisconnectClaude,
  usageGet,
  usageSessions,
} from './usage'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(() => Promise.resolve([])) }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }))

it('ipc/usage calls the Rust commands and listens to its event', async () => {
  await usageGet()
  await usageConnectClaude()
  await usageDisconnectClaude()
  await usageSessions()
  await usageContext('s' as SessionId)
  expect(vi.mocked(invoke).mock.calls.map(([command]) => command)).toEqual([
    'usage_get',
    'usage_connect_claude',
    'usage_disconnect_claude',
    'usage_sessions',
    'usage_context',
  ])
  expect(invoke).toHaveBeenLastCalledWith('usage_context', { sessionId: 's' })
  const handler = vi.fn()
  await onUsageUpdated(handler)
  const [event, listener] = vi.mocked(listen).mock.calls[0]!
  expect(event).toBe('usage://updated')
  listener({ event, id: 1, payload: [] })
  expect(handler).toHaveBeenCalledWith([])
  await onUsageSessions(handler)
  expect(vi.mocked(listen).mock.calls[1]![0]).toBe('usage://sessions')
})
