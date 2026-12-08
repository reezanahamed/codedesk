import { Terminal } from '@xterm/xterm'
import { describe, expect, it } from 'vitest'
import { exitMessage, LOST_MESSAGE, MOVED_MESSAGE, SCREEN_RESET } from './exit-message'

function write(terminal: Terminal, data: string): Promise<void> {
  return new Promise((resolve) => terminal.write(data, resolve))
}

describe('SCREEN_RESET', () => {
  it('undoes the modes a program left on, and keeps the scrollback', async () => {
    const terminal = new Terminal({ allowProposedApi: true, rows: 5, cols: 20 })
    await write(terminal, 'one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\r\n')
    const scrollback = terminal.buffer.normal.length
    // What vim / htop / claude turn on: alternate screen, mouse, paste, hidden cursor, keys.
    await write(terminal, '\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[?25l\x1b[?1h\x1b=')
    expect(terminal.buffer.active.type).toBe('alternate')
    await write(terminal, SCREEN_RESET)
    expect(terminal.buffer.active.type).toBe('normal')
    expect(terminal.modes).toMatchObject({
      mouseTrackingMode: 'none',
      bracketedPasteMode: false,
      applicationCursorKeysMode: false,
      applicationKeypadMode: false,
    })
    expect(terminal.buffer.normal.length).toBe(scrollback)
    expect(terminal.buffer.normal.getLine(0)?.translateToString(true)).toBe('one')
    terminal.dispose()
  })

  it('comes before every "the program has ended" line', () => {
    const exit = { sessionId: 'x' as never, code: 1, signal: null, lost: false, moved: false }
    for (const message of [LOST_MESSAGE, MOVED_MESSAGE, exitMessage(exit)]) {
      expect(message.startsWith(SCREEN_RESET)).toBe(true)
    }
  })
})
