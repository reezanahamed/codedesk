import { TERMINAL_FONT_FALLBACK } from '../../lib/constants'
import type { Settings } from '../../lib/ipc/settings'
import type { TextSizes } from '../../lib/theme/text-size'
import type { AccentPreset } from '../../lib/theme/theme'
import type { TerminalLook } from './renderer/types'

/**
 * The renderer's look from Settings → Terminal, the accent and the scaled text sizes.
 * The font name is checked in Rust (letters, digits, space, `-_.`), so the
 * quotes can't be broken out of.
 */
export function terminalLook(
  terminal: Settings['terminal'],
  sizes: TextSizes,
  accent: AccentPreset,
): TerminalLook {
  return {
    fontFamily: `"${terminal.fontFamily}", ${TERMINAL_FONT_FALLBACK}`,
    // Without CSS (tests) the sizes are 0: the setting itself still counts.
    fontSize: sizes['terminal-font-size'] || terminal.fontSize,
    lineHeightPx: sizes['terminal-line-height'],
    cursorStyle: terminal.cursorStyle,
    scrollback: terminal.scrollback,
    gpu: terminal.gpu,
    accent,
  }
}

/** The parts of a look that change the cell size. */
export type TerminalFont = Pick<TerminalLook, 'fontFamily' | 'fontSize' | 'lineHeightPx'>

export function fontOf(look: TerminalLook): TerminalFont {
  return { fontFamily: look.fontFamily, fontSize: look.fontSize, lineHeightPx: look.lineHeightPx }
}

/** Same cell size: nothing to measure again. */
export function sameFont(a: TerminalFont, b: TerminalFont): boolean {
  return (
    a.fontFamily === b.fontFamily && a.fontSize === b.fontSize && a.lineHeightPx === b.lineHeightPx
  )
}
