import type { ITheme } from '@xterm/xterm'
import type { AccentPreset, TokenName } from '../../../lib/theme/theme'

/** Reads a resolved design token (e.g. `readToken` from theme.ts). */
export type TokenReader = (name: TokenName) => string

/**
 * xterm theme from the design tokens (ui-spec §4). The selection is read for
 * `accent` itself: xterm keeps colors, so it must not depend on whether the page
 * already switched `--accent-selection`.
 */
export function buildTerminalTheme(read: TokenReader, accent: AccentPreset): ITheme {
  return {
    background: read('bg-base'),
    foreground: read('text'),
    cursor: read('terminal-cursor'),
    cursorAccent: read('terminal-cursor-text'),
    selectionBackground: read(`accent-${accent}-selection`),
    selectionInactiveBackground: read('terminal-selection-inactive'),
    black: read('ansi-black'),
    red: read('ansi-red'),
    green: read('ansi-green'),
    yellow: read('ansi-yellow'),
    blue: read('ansi-blue'),
    magenta: read('ansi-magenta'),
    cyan: read('ansi-cyan'),
    white: read('ansi-white'),
    brightBlack: read('ansi-bright-black'),
    brightRed: read('ansi-bright-red'),
    brightGreen: read('ansi-bright-green'),
    brightYellow: read('ansi-bright-yellow'),
    brightBlue: read('ansi-bright-blue'),
    brightMagenta: read('ansi-bright-magenta'),
    brightCyan: read('ansi-bright-cyan'),
    brightWhite: read('ansi-bright-white'),
    scrollbarSliderBackground: read('bg-selected'),
    scrollbarSliderHoverBackground: read('border-strong'),
    scrollbarSliderActiveBackground: read('text-dim'),
  }
}

/** Highlight colors for find-in-terminal matches. */
export function buildFindDecorations(read: TokenReader) {
  return {
    matchBackground: read('terminal-find-match'),
    matchOverviewRuler: read('warning'),
    activeMatchBackground: read('terminal-find-active'),
    activeMatchColorOverviewRuler: read('accent'),
  }
}
