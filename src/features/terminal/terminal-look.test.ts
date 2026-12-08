import { describe, expect, it } from 'vitest'
import { DEFAULT_SETTINGS } from '../../lib/ipc/settings'
import { readBaseTextSizes } from '../../lib/theme/text-size'
import type { TerminalLook } from './renderer/types'
import { fontOf, sameFont, terminalLook } from './terminal-look'

const sizes = {
  ...readBaseTextSizes(() => 0),
  'terminal-font-size': 15,
  'terminal-line-height': 25,
}

describe('terminalLook', () => {
  it('takes the settings, the accent and the scaled sizes', () => {
    const terminal = { ...DEFAULT_SETTINGS.terminal, cursorStyle: 'bar' as const, gpu: false }
    expect(terminalLook(terminal, sizes, 'blue')).toEqual({
      fontFamily: '"JetBrains Mono", ui-monospace, monospace',
      fontSize: 15,
      lineHeightPx: 25,
      cursorStyle: 'bar',
      scrollback: 10_000,
      gpu: false,
      accent: 'blue',
    })
  })

  it('without CSS the font size of the setting counts', () => {
    const look = terminalLook(
      { ...DEFAULT_SETTINGS.terminal, fontSize: 18 },
      readBaseTextSizes(() => 0),
      'orange',
    )
    expect(look.fontSize).toBe(18)
  })
})

describe('sameFont', () => {
  it('only family, size and row height count', () => {
    const look = terminalLook(DEFAULT_SETTINGS.terminal, sizes, 'orange')
    const font = fontOf(look)
    const otherCursor: TerminalLook = {
      ...look,
      cursorStyle: 'bar',
      scrollback: 5,
      accent: 'green',
    }
    expect(sameFont(otherCursor, font)).toBe(true)
    expect(sameFont({ ...look, fontSize: 16 }, font)).toBe(false)
    expect(sameFont({ ...look, fontFamily: 'x' }, font)).toBe(false)
    expect(sameFont({ ...look, lineHeightPx: 26 }, font)).toBe(false)
  })
})
