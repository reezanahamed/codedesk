import { describe, expect, it } from 'vitest'
import type { TokenName } from '../../../lib/theme/theme'
import { buildFindDecorations, buildTerminalTheme } from './xterm-theme'

/** Reads tokens from a fixed table; unknown names fail loudly. */
function reader(values: Partial<Record<TokenName, string>>) {
  return (name: TokenName) => values[name] ?? `<${name}>`
}

describe('terminal theme from tokens', () => {
  it('maps every ANSI color and the base colors', () => {
    const theme = buildTerminalTheme(
      reader({ 'bg-base': '#141413', 'ansi-red': '#e48a8a' }),
      'orange',
    )
    expect(theme.background).toBe('#141413')
    expect(theme.red).toBe('#e48a8a')
    expect(theme.brightWhite).toBe('<ansi-bright-white>')
    expect(theme.cursor).toBe('<terminal-cursor>')
    const record = theme as Record<string, string | undefined>
    for (const color of ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white']) {
      const bright = `bright${color.charAt(0).toUpperCase()}${color.slice(1)}`
      expect(record[color]).toMatch(/^(#|<ansi-)/)
      expect(record[bright]).toMatch(/^<ansi-bright-/)
    }
  })

  it('the selection follows the accent (12.24)', () => {
    const read = reader({
      'accent-orange-selection': 'rgba(217, 119, 87, 0.32)',
      'accent-blue-selection': 'rgba(122, 167, 217, 0.32)',
    })
    expect(buildTerminalTheme(read, 'orange').selectionBackground).toBe('rgba(217, 119, 87, 0.32)')
    expect(buildTerminalTheme(read, 'blue').selectionBackground).toBe('rgba(122, 167, 217, 0.32)')
  })

  it('find decorations use the find tokens', () => {
    const find = buildFindDecorations(reader({ 'terminal-find-match': '#4a3f2a' }))
    expect(find.matchBackground).toBe('#4a3f2a')
    expect(find.activeMatchColorOverviewRuler).toBe('<accent>')
  })
})
