import { PASTE_PREVIEW_MAX_LINES } from '../../lib/constants'

/**
 * Control characters a paste must not send (12.18): all C0 controls but tab and
 * line breaks, DEL, and C1 controls. ESC would let a paste end bracketed paste
 * early (`ESC [201~`) and run the rest as typed; others are editor commands at a
 * shell prompt (Ctrl+O runs the line in bash).
 */
// eslint-disable-next-line no-control-regex
const UNSAFE_PASTE_CHARS = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g

/** The paste without the control characters a program could take as commands. */
export function cleanPaste(text: string): string {
  return text.replace(UNSAFE_PASTE_CHARS, '')
}

/** Split on any line ending (\r\n, \n or \r). */
function lines(text: string): string[] {
  return text.split(/\r\n|\n|\r/)
}

/** Number of lines the paste would run (a trailing line break adds none). */
export function countPasteLines(text: string): number {
  const all = lines(text)
  return all.at(-1) === '' ? all.length - 1 : all.length
}

/**
 * ui-spec §5.15 / decision #53: warn only for multi-line text at a plain shell
 * prompt. When the program turned bracketed paste on (claude, codex, modern
 * shells, vim) the text is not run line by line, so there is nothing to warn
 * about — and long prompts must paste instantly.
 */
export function pasteNeedsWarning(
  text: string,
  bracketedPasteMode: boolean,
  warningEnabled: boolean,
): boolean {
  if (!warningEnabled || bracketedPasteMode) return false
  return /[\r\n]/.test(text.replace(/(\r\n|\n|\r)$/, ''))
}

/** The first lines of a paste for the warning dialog, and how many were left out. */
export function pastePreview(text: string): { lines: string[]; hidden: number } {
  const all = lines(text)
  if (all.at(-1) === '') all.pop()
  const shown = all.slice(0, PASTE_PREVIEW_MAX_LINES)
  return { lines: shown, hidden: all.length - shown.length }
}
