import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { SSH_ROUND_TRIP_POLL_MS } from '../constants'
import { sshRoundTrip } from '../ipc/ssh'
import type { ConnectionId } from '../ipc/types'
import { RoundTripStore } from './round-trip.svelte'

vi.mock('../ipc/ssh', () => ({ sshRoundTrip: vi.fn() }))

const ID = 'c1' as ConnectionId

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

it('measures now and regularly; no answer shows no number; stops when told', async () => {
  const store = new RoundTripStore()
  vi.mocked(sshRoundTrip).mockResolvedValueOnce(24).mockRejectedValueOnce(new Error('no'))
  const stop = store.watch(ID)
  await vi.advanceTimersByTimeAsync(0)
  expect(store.ms.get(ID)).toBe(24)
  await vi.advanceTimersByTimeAsync(SSH_ROUND_TRIP_POLL_MS)
  expect(store.ms.has(ID)).toBe(false)
  stop()
  await vi.advanceTimersByTimeAsync(SSH_ROUND_TRIP_POLL_MS * 3)
  expect(sshRoundTrip).toHaveBeenCalledTimes(2)
})
