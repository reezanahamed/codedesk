import { SPLITTER_KEY_STEP, SPLITTER_KEY_STEP_LARGE } from '../constants'
import { clamp } from '../utils/math'

/**
 * Which side of the splitter the resized panel is on. `start` = panel is to the
 * left (sidebar): moving right makes it wider. `end` = panel is to the right
 * (viewer): moving left makes it wider.
 */
export type SplitterSide = 'start' | 'end'

export interface SplitterRange {
  value: number
  min: number
  max: number
  side: SplitterSide
}

/** New width after dragging the splitter `deltaX` px from where the drag began. */
export function dragResize(
  startValue: number,
  deltaX: number,
  range: Omit<SplitterRange, 'value'>,
): number {
  const signed = range.side === 'start' ? deltaX : -deltaX
  return clamp(startValue + signed, range.min, range.max)
}

/**
 * New width for a key press on the focused splitter, or null if the key does
 * nothing. Arrows move by a step (bigger with Shift) in the direction of the
 * arrow; Home/End jump to the smallest/largest width.
 */
export function keyResize(key: string, shiftKey: boolean, range: SplitterRange): number | null {
  const step = shiftKey ? SPLITTER_KEY_STEP_LARGE : SPLITTER_KEY_STEP
  const grow = range.side === 'start' ? 'ArrowRight' : 'ArrowLeft'
  const shrink = range.side === 'start' ? 'ArrowLeft' : 'ArrowRight'
  switch (key) {
    case grow:
      return clamp(range.value + step, range.min, range.max)
    case shrink:
      return clamp(range.value - step, range.min, range.max)
    case 'Home':
      return range.min
    case 'End':
      return range.max
    default:
      return null
  }
}
