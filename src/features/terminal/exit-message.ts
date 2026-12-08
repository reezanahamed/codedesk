import type { PtyExit } from '../../lib/ipc/pty'

/** SGR "dim" and "reset" — the note should look quieter than program output. */
const DIM = '\x1b[2m'
const RESET = '\x1b[0m'
/** SGR green: good news. */
const GREEN = '\x1b[32m'

/**
 * Undoes the screen modes a program that didn't end by itself may have left on: alternate
 * screen, scroll region (apt's progress bar), mouse reporting, focus events, bracketed
 * paste, synchronized output, application keys, line-drawing letters, colors, hidden
 * cursor. The next shell would otherwise start inside them. Keeps the scrollback (no
 * full reset).
 */
export const SCREEN_RESET =
  '\x1b[?1049l' +
  '\x1b7\x1b[r\x1b8' +
  '\x1b[?9l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l\x1b[?1016l' +
  '\x1b[?1004l\x1b[?2004l\x1b[?2026l' +
  '\x1b[?1l\x1b>' +
  '\x1b(B' +
  RESET +
  '\x1b[?25h'

/** Lines written when the connection to a server broke, and when a new shell starts. */
export const LOST_MESSAGE = `${SCREEN_RESET}\r\n${DIM}[Connection lost. The programs in this tab have stopped.]${RESET}\r\n`
export const RECONNECTED_MESSAGE = `${DIM}[Connected again. This is a new shell.]${RESET}\r\n`
/** The terminal on the server couldn't be started. */
export const START_FAILED_MESSAGE = `\r\n${DIM}[No terminal. Press Enter to try again.]${RESET}\r\n`

/** A server terminal the helper kept while the app was closed (screen 7). */
export function reattachedMessage(server: string): string {
  return `${GREEN}Reconnected to ${server} — the helper kept this session running.${RESET}\r\n`
}

/** Another app has opened this terminal. */
export const MOVED_MESSAGE = `${SCREEN_RESET}\r\n${DIM}[This terminal was opened in another window or on another computer. Press Enter to open it here.]${RESET}\r\n`

/** First line of a server terminal without the helper. `reason`: why it isn't used. */
export function notKeptMessage(reason: string | null): string {
  const why = reason ? ` (${reason})` : ''
  return `${DIM}[Programs here stop if the connection drops${why}.]${RESET}\r\n`
}

/** Line written into the terminal when its shell has ended. */
export function exitMessage(exit: PtyExit): string {
  const how = exit.signal ? `was stopped (${exit.signal})` : `exited with code ${exit.code}`
  return `${SCREEN_RESET}\r\n${DIM}[Shell ${how}. Press Enter to start a new shell.]${RESET}\r\n`
}
