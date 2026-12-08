import { createSubscriber } from 'svelte/reactivity'
import { CLOCK_TICK_MS } from '../constants'

const subscribe = createSubscriber((update) => {
  const timer = setInterval(update, CLOCK_TICK_MS)
  return () => clearInterval(timer)
})

/** The time now (Unix ms). Inside a component, texts like "1 min ago" stay up to date. */
export function currentTime(): number {
  subscribe()
  return Date.now()
}
