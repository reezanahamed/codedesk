import type { IDisposable, Terminal } from '@xterm/xterm'
import { TERMINAL_SIGNAL_MAX_CHARS } from '../../../lib/constants'
import type { AgentSignal } from '../../../lib/ipc/agents'

/**
 * OSC 7501 support reply (Program Status Protocol, revision 0.4). It is sent the
 * same way as xterm's own replies, so it arrives before the DA1 answer programs
 * use to tell "not supported".
 */
export const STATUS_QUERY_REPLY =
  '\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\'

/** `OSC 9 ; 4 ; …` and friends are commands (progress bar…), not notifications. */
const OSC9_COMMAND = /^\d+(;|$)/

/** Text of `OSC 9 ; text`, or null if it isn't a notification. */
export function osc9Text(data: string): string | null {
  return data && !OSC9_COMMAND.test(data) ? data : null
}

/** Text of `OSC 777 ; notify ; title ; body`, or null. */
export function osc777Text(data: string): string | null {
  const [command, title = '', ...body] = data.split(';')
  if (command !== 'notify') return null
  return body.join(';') || title || null
}

/** A window title from a program, cut to `TERMINAL_SIGNAL_MAX_CHARS`. */
export function clipTitle(title: string): string {
  return title.slice(0, TERMINAL_SIGNAL_MAX_CHARS)
}

type HookedTerminal = Pick<Terminal, 'parser' | 'onBell' | 'onTitleChange' | 'input'>

/** Reports the escape sequences agents use to say what they do. */
export function watchAgentSignals(
  term: HookedTerminal,
  report: (signal: AgentSignal) => void,
): IDisposable[] {
  const notification = (text: string | null) => {
    if (text) report({ type: 'notification', text })
    return true
  }
  // Too long to be a real signal: taken (so xterm does nothing either), not reported.
  const tooLong = (data: string) => data.length > TERMINAL_SIGNAL_MAX_CHARS
  return [
    term.parser.registerOscHandler(7501, (data) => {
      if (tooLong(data)) return true
      if (data.trim() === '?') term.input(STATUS_QUERY_REPLY, false)
      else report({ type: 'status', payload: data })
      return true
    }),
    term.parser.registerOscHandler(9, (data) => tooLong(data) || notification(osc9Text(data))),
    term.parser.registerOscHandler(777, (data) => tooLong(data) || notification(osc777Text(data))),
    // Shell integration: a new prompt. Others may want the sequence too.
    term.parser.registerOscHandler(133, (data) => {
      if (data === 'A' || data.startsWith('A;')) report({ type: 'promptStart' })
      return false
    }),
    // RIS (`reset`): xterm still has to do its own reset.
    term.parser.registerEscHandler({ final: 'c' }, () => {
      report({ type: 'reset' })
      return false
    }),
    term.onBell(() => report({ type: 'bell' })),
    term.onTitleChange((text) => report({ type: 'title', text: clipTitle(text) })),
  ]
}
