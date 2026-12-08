import { SvelteMap } from 'svelte/reactivity'
import { SSH_ROUND_TRIP_POLL_MS } from '../constants'
import { sshRoundTrip } from '../ipc/ssh'
import type { ConnectionId } from '../ipc/types'

/** Time to a server and back, for the status bar ("connected · 24 ms", workflow 07). */
export class RoundTripStore {
  /** Last measured milliseconds per connection. */
  readonly ms = new SvelteMap<ConnectionId, number>()

  /** Measure now and then regularly, until the returned function is called. */
  watch(connectionId: ConnectionId): () => void {
    let stopped = false
    const measure = () => {
      sshRoundTrip(connectionId)
        .then((ms) => {
          if (!stopped) this.ms.set(connectionId, ms)
        })
        // No answer: show no number rather than an old one.
        .catch(() => this.ms.delete(connectionId))
    }
    measure()
    const timer = setInterval(measure, SSH_ROUND_TRIP_POLL_MS)
    return () => {
      stopped = true
      clearInterval(timer)
    }
  }
}

export const roundTrips = new RoundTripStore()
