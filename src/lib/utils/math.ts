/** Keep `value` between `min` and `max` (inclusive). If `min > max`, `min` wins. */
export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value))
}
