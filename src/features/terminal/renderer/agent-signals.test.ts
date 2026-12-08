import { Terminal } from '@xterm/xterm'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { TERMINAL_SIGNAL_MAX_CHARS } from '../../../lib/constants'
import type { AgentSignal } from '../../../lib/ipc/agents'
import { osc777Text, osc9Text, STATUS_QUERY_REPLY, watchAgentSignals } from './agent-signals'

// The real xterm.js parser (it needs no canvas for this).
describe('watchAgentSignals', () => {
  let term: Terminal
  let signals: AgentSignal[]
  let replies: string[]
  const write = (data: string) => new Promise<void>((resolve) => term.write(data, resolve))

  beforeEach(() => {
    term = new Terminal({ allowProposedApi: true })
    signals = []
    replies = []
    term.onData((data) => replies.push(data))
    watchAgentSignals(term, (signal) => signals.push(signal))
  })
  afterEach(() => term.dispose())

  it('reports OSC 7501 with both terminators', async () => {
    await write('\x1b]7501;state=working:app=codex\x1b\\\x1b]7501;state=clear\x07')
    expect(signals).toEqual([
      { type: 'status', payload: 'state=working:app=codex' },
      { type: 'status', payload: 'state=clear' },
    ])
    expect(replies).toEqual([])
  })

  it('answers the support query before DA1, as programs expect', async () => {
    await write('\x1b]7501;?\x07\x1b[c')
    expect(replies).toHaveLength(2)
    expect(replies[0]).toBe(STATUS_QUERY_REPLY)
    expect(replies[1]).toMatch(/^\x1b\[\?/) // eslint-disable-line no-control-regex
    expect(signals).toEqual([])
  })

  it('reports titles, notifications, bells, prompts and resets', async () => {
    await write('\x1b]0;⠙ shop\x07\x1b]9;Done!\x07\x1b]9;4;1;50\x07\x07')
    await write('\x1b]777;notify;Codex;Run tests?\x1b\\\x1b]133;A\x07\x1b]133;C\x07\x1bc')
    expect(signals).toEqual([
      { type: 'title', text: '⠙ shop' },
      { type: 'notification', text: 'Done!' },
      { type: 'bell' },
      { type: 'notification', text: 'Run tests?' },
      { type: 'promptStart' },
      { type: 'reset' },
    ])
  })

  it('ignores huge signals and cuts huge titles', async () => {
    const huge = 'x'.repeat(TERMINAL_SIGNAL_MAX_CHARS + 1)
    await write(`\x1b]9;${huge}\x07\x1b]7501;${huge}\x07\x1b]777;notify;t;${huge}\x07`)
    expect(signals).toEqual([])
    await write(`\x1b]2;${huge}\x07`)
    expect(signals).toEqual([{ type: 'title', text: huge.slice(0, TERMINAL_SIGNAL_MAX_CHARS) }])
  })
})

describe('notification texts', () => {
  it('OSC 9: text, not progress commands', () => {
    expect(osc9Text('3 tests failed')).toBe('3 tests failed')
    for (const command of ['4;1;50', '4', '']) expect(osc9Text(command)).toBeNull()
  })

  it('OSC 777: body, else title', () => {
    expect(osc777Text('notify;Claude;a;b')).toBe('a;b')
    expect(osc777Text('notify;Claude')).toBe('Claude')
    expect(osc777Text('precmd')).toBeNull()
    expect(osc777Text('notify')).toBeNull()
  })
})
