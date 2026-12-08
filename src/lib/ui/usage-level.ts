import { USAGE_DANGER_PERCENT, USAGE_WARNING_PERCENT } from '../constants'

/** Bar color level (ui-spec §5.4): accent < 70%, warning 70–89%, danger ≥ 90%. */
export type UsageLevel = 'normal' | 'warning' | 'danger'

export function usageLevel(percent: number): UsageLevel {
  if (percent >= USAGE_DANGER_PERCENT) return 'danger'
  if (percent >= USAGE_WARNING_PERCENT) return 'warning'
  return 'normal'
}

const LEVEL_COLORS: Record<UsageLevel, string> = {
  normal: 'var(--accent)',
  warning: 'var(--warning)',
  danger: 'var(--danger)',
}

/** CSS color for a percentage. */
export function usageColor(percent: number): string {
  return LEVEL_COLORS[usageLevel(percent)]
}
