/** Short relative times ("2 hours ago", "yesterday", "in 1h 20m"), as in the mockups. */

import { formatCount } from './format'

const SECOND_MS = 1000
const MINUTE_MS = 60 * SECOND_MS
const HOUR_MS = 60 * MINUTE_MS
const DAY_MS = 24 * HOUR_MS
const WEEK_MS = 7 * DAY_MS
const MINUTES_PER_HOUR = 60
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
/** Older than this shows a date instead of "N days ago". */
const MAX_DAYS_AGO = 30

/** Whole seconds until `untilMs` for a countdown ("in 3 s"): at least 1 while it runs. */
export function secondsLeft(untilMs: number, nowMs: number = Date.now()): number {
  return Math.max(1, Math.ceil((untilMs - nowMs) / SECOND_MS))
}

function plural(count: number, unit: string): string {
  return `${formatCount(count, unit)} ago`
}

/** How long ago `thenMs` was, seen from `nowMs` (both Unix ms). */
export function timeAgo(thenMs: number, nowMs: number = Date.now()): string {
  const elapsed = Math.max(0, nowMs - thenMs)
  if (elapsed < MINUTE_MS) return 'just now'
  if (elapsed < HOUR_MS) return `${Math.floor(elapsed / MINUTE_MS)} min ago`
  if (elapsed < DAY_MS) return plural(Math.floor(elapsed / HOUR_MS), 'hour')
  const days = Math.floor(elapsed / DAY_MS)
  if (days === 1) return 'yesterday'
  if (days < MAX_DAYS_AGO) return plural(days, 'day')
  return new Date(thenMs).toLocaleDateString()
}

/** How long something takes or took: "less than 1 min", "5 min", "2 h", "3 days". */
export function duration(ms: number): string {
  if (ms < MINUTE_MS) return 'less than 1 min'
  if (ms < HOUR_MS) return `${Math.floor(ms / MINUTE_MS)} min`
  if (ms < DAY_MS) return `${Math.floor(ms / HOUR_MS)} h`
  const days = Math.floor(ms / DAY_MS)
  return formatCount(days, 'day')
}

/** When something in the future happens: "in 1h 05m" within a day, then "Tue 09:00", then a date. */
export function timeUntil(thenMs: number, nowMs: number = Date.now()): string {
  const left = Math.max(0, thenMs - nowMs)
  if (left < DAY_MS) {
    // Rounded up: "in 1m" until it happens, never "in 0m".
    const minutes = Math.max(1, Math.ceil(left / MINUTE_MS))
    const hours = Math.floor(minutes / MINUTES_PER_HOUR)
    const rest = minutes % MINUTES_PER_HOUR
    return hours === 0 ? `in ${rest}m` : `in ${hours}h ${String(rest).padStart(2, '0')}m`
  }
  const then = new Date(thenMs)
  if (left >= WEEK_MS) return then.toLocaleDateString()
  const time = [then.getHours(), then.getMinutes()].map((n) => String(n).padStart(2, '0'))
  return `${WEEKDAYS[then.getDay()]} ${time.join(':')}`
}
