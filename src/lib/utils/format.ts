/** Text formatting for sizes and token counts. */

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const
const UNIT_STEP = 1024
/** Below this a size keeps one decimal (`2.4 MB`, but `48 MB`). */
const ONE_DECIMAL_BELOW = 10

/** `18432` → `18 KB`, `2516582` → `2.4 MB` (1 KB = 1024 bytes). */
export function formatBytes(bytes: number): string {
  let value = bytes
  let unit = 0
  while (value >= UNIT_STEP && unit < UNITS.length - 1) {
    value /= UNIT_STEP
    unit++
  }
  const decimals = unit > 0 && value < ONE_DECIMAL_BELOW ? 1 : 0
  return `${Number(value.toFixed(decimals))} ${UNITS[unit]}`
}

const THOUSAND = 1000
const MILLION = THOUSAND * THOUSAND

/** `685` → `685`, `98900` → `98.9K`, `1000000` → `1M`. */
export function formatTokens(tokens: number): string {
  // 999950 and more would be rounded to "1000K".
  const millions = Math.round(tokens / 100) / 10 >= THOUSAND
  if (tokens < THOUSAND) return String(tokens)
  return millions
    ? `${Number((tokens / MILLION).toFixed(1))}M`
    : `${Number((tokens / THOUSAND).toFixed(1))}K`
}

/** "1 agent", "2 agents": the count with the right word. */
export function formatCount(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`
}
