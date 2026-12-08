import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { AGENT_SIGNALS_FLUSH_MS, AGENT_SIGNALS_MAX } from '../../lib/constants'
import { agentSignals } from '../../lib/ipc/agents'
import type { SessionId } from '../../lib/ipc/types'
import { SignalQueue } from './signal-queue'

vi.mock('../../lib/ipc/agents', () => ({ agentSignals: vi.fn() }))

const ID = 's' as SessionId
const status = (payload: string) => ({ type: 'status', payload }) as const
const title = (text: string) => ({ type: 'title', text }) as const
const flush = () => vi.advanceTimersByTimeAsync(AGENT_SIGNALS_FLUSH_MS)

describe('SignalQueue', () => {
  let queue: SignalQueue

  beforeEach(() => {
    vi.useFakeTimers()
    vi.mocked(agentSignals).mockReset().mockResolvedValue()
    queue = new SignalQueue()
    queue.start(ID)
  })
  afterEach(() => vi.useRealTimers())

  it('sends one batch at a time, in order', async () => {
    let finish: () => void = () => {}
    vi.mocked(agentSignals).mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    queue.push(status('a'))
    queue.push(status('b'))
    await flush()
    expect(agentSignals).toHaveBeenCalledExactlyOnceWith(ID, [status('a'), status('b')])
    queue.push(status('c'))
    await flush()
    expect(agentSignals).toHaveBeenCalledTimes(1)
    finish()
    await flush()
    expect(agentSignals).toHaveBeenLastCalledWith(ID, [status('c')])
  })

  it('a spinning title is sent once', async () => {
    for (const frame of '⠋⠙⠹⠸') {
      queue.push(title(`${frame} shop`))
      await flush()
    }
    expect(agentSignals).toHaveBeenCalledTimes(1)
    queue.push(title('⠋ other'))
    queue.push(title('shop'))
    await flush()
    expect(agentSignals).toHaveBeenLastCalledWith(ID, [title('shop')])
  })

  it('a flood is cut: one bell, the newest signals', async () => {
    for (let i = 0; i < 500; i++) queue.push({ type: 'bell' })
    for (let i = 0; i < 500; i++) queue.push(status(`${i}`))
    await flush()
    const batch = vi.mocked(agentSignals).mock.calls[0]![1]
    expect(batch).toHaveLength(AGENT_SIGNALS_MAX)
    expect(batch.at(-1)).toEqual(status('499'))
  })

  it('goes on after a failed call, and stops for good with the session', async () => {
    vi.mocked(agentSignals).mockRejectedValueOnce({ code: 'x', message: 'x' })
    queue.push(status('a'))
    await flush()
    queue.push(status('b'))
    await flush()
    expect(agentSignals).toHaveBeenCalledTimes(2)
    queue.push(status('c'))
    queue.stop()
    await flush()
    expect(agentSignals).toHaveBeenCalledTimes(2)
  })
})
