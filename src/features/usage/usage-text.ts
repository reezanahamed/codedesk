import type { UsageWindow } from '../../lib/ipc/usage'
import { timeUntil } from '../../lib/utils/time'

const HOUR_MINUTES = 60
const DAY_MINUTES = 24 * HOUR_MINUTES
const WEEK_MINUTES = 7 * DAY_MINUTES

/** `5h`, `week`; other lengths as `12h` or `30d`. */
export function windowLabel(minutes: number): string {
  if (minutes === WEEK_MINUTES) return 'week'
  if (minutes <= DAY_MINUTES) return `${Math.round(minutes / HOUR_MINUTES)}h`
  return `${Math.round(minutes / DAY_MINUTES)}d`
}

export interface ShownWindow {
  label: string
  /** null = not known: the window has started again since the last report. */
  percent: number | null
  note: string
}

/** One bar of the panel, seen at `nowMs`. */
export function shownWindow(window: UsageWindow, nowMs: number): ShownWindow {
  const label = windowLabel(window.minutes)
  const resets = window.resetsAtMs
  if (resets !== null && resets <= nowMs) {
    return { label, percent: null, note: 'has reset · no new numbers yet' }
  }
  return {
    label,
    percent: window.usedPercent,
    note: resets === null ? '' : `resets ${timeUntil(resets, nowMs)}`,
  }
}
