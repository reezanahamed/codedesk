import type { ContextList, ContextRow, SessionInfo } from '../../lib/ipc/usage'
import { CLAUDE_AGENT } from '../../lib/stores/usage.svelte'
import type { TokenName } from '../../lib/theme/theme'

/** Codex runs with its own default effort until you choose one. */
const EFFORT_NOT_CHOSEN = 'default'
const PERCENT = 100

/** Claude's names for the parts → colors. New names get the "other" color. */
const ROW_COLORS: Record<string, TokenName> = {
  Messages: 'context-messages',
  'System tools': 'context-tools',
  'MCP tools': 'context-mcp',
  Skills: 'context-skills',
  'System prompt': 'context-prompt',
  'Memory files': 'context-memory',
}

/** Effort as shown; null = the model has none. */
export function effortText(info: SessionInfo): string | null {
  if (info.effort !== null || info.agent === CLAUDE_AGENT || info.model === null) return info.effort
  return EFFORT_NOT_CHOSEN
}

/** `Opus 5.5 · high`; just the agent's name while nothing is known. */
export function sessionText(info: SessionInfo): string {
  return [info.model ?? info.agent, effortText(info)].filter((part) => part !== null).join(' · ')
}

export interface ShownRow {
  name: string
  tokens: number
  percent: number
  /** CSS color. */
  color: string
  /** Drawn in the bar (free space is the bar's background). */
  inBar: boolean
}

function rowColor(row: ContextRow): TokenName {
  if (row.kind === 'free') return 'context-free'
  if (row.kind === 'buffer') return 'context-buffer'
  return ROW_COLORS[row.name] ?? 'context-other'
}

/** Claude's list: used parts first, the biggest on top; then buffer and free space. */
export function contextRows(list: ContextList): ShownRow[] {
  const order = { used: 0, buffer: 1, free: 2 } as const
  return [...list.rows]
    .sort((a, b) => order[a.kind] - order[b.kind] || b.tokens - a.tokens)
    .map((row) => ({
      name: row.name,
      tokens: row.tokens,
      percent: (row.tokens / list.windowTokens) * PERCENT,
      color: `var(--${rowColor(row)})`,
      inBar: row.kind !== 'free',
    }))
}

export interface ContextTotals {
  percent: number
  usedTokens: number
  windowTokens: number
}

/** The totals of the popup: from the full list if there is one, so both agree. */
export function contextTotals(info: SessionInfo, list: ContextList | null): ContextTotals | null {
  if (list) {
    const { usedTokens, windowTokens } = list
    return { percent: (usedTokens / windowTokens) * PERCENT, usedTokens, windowTokens }
  }
  const { usedPercent, usedTokens, windowTokens } = info
  if (usedPercent === null || usedTokens === null || windowTokens === null) return null
  return { percent: usedPercent, usedTokens, windowTokens }
}
