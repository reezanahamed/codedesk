import { beforeEach, describe, expect, it, vi } from 'vitest'
import { TERMINAL_ACK_STEP_BYTES } from '../../lib/constants'
import { agentSignals } from '../../lib/ipc/agents'
import {
  onPtyExit,
  ptyAck,
  ptyKill,
  ptyResize,
  ptySpawn,
  ptyWrite,
  type PtyExit,
  type PtySpawnOptions,
} from '../../lib/ipc/pty'
import type { SessionId } from '../../lib/ipc/types'
import { FakeRenderer } from './renderer/fake-renderer'
import { TerminalSession } from './terminal-session'

vi.mock('../../lib/ipc/agents', () => ({ agentSignals: vi.fn(() => Promise.resolve()) }))
vi.mock('../../lib/ipc/pty', () => ({
  ptySpawn: vi.fn(),
  ptyWrite: vi.fn(() => Promise.resolve()),
  ptyResize: vi.fn(() => Promise.resolve()),
  ptyAck: vi.fn(() => Promise.resolve()),
  ptyDetach: vi.fn(() => Promise.resolve()),
  ptyKill: vi.fn(() => Promise.resolve()),
  onPtyExit: vi.fn(),
}))

const ID = 'aaaaaaaa-0000-4000-8000-000000000001' as SessionId
const OTHER = 'bbbbbbbb-0000-4000-8000-000000000002' as SessionId

let emitExit: (exit: PtyExit) => void = () => {}
let spawnOptions: PtySpawnOptions | undefined
const stopListening = vi.fn()

function setup() {
  const renderer = new FakeRenderer()
  const onExit = vi.fn()
  const onError = vi.fn()
  const session = new TerminalSession(renderer, {
    location: { kind: 'local' },
    cwd: '/tmp',
    onExit,
    onError,
  })
  return { renderer, session, onExit, onError }
}

describe('TerminalSession', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.mocked(onPtyExit).mockImplementation(async (handler) => {
      emitExit = handler
      return stopListening
    })
    vi.mocked(ptySpawn).mockImplementation(async (options) => {
      spawnOptions = options
      return ID
    })
  })

  it('spawns at the fitted size in the requested folder', async () => {
    const { session } = setup()
    await session.start()
    expect(spawnOptions).toMatchObject({
      location: { kind: 'local' },
      cwd: '/tmp',
      cols: 100,
      rows: 30,
    })
    expect(session.running).toBe(true)
  })

  it('uses the current size when the host is hidden', async () => {
    const { renderer, session } = setup()
    renderer.fitResult = null
    await session.start()
    expect(spawnOptions).toMatchObject({ cols: 80, rows: 24 })
  })

  it('a replay answers no questions and rings no bells', async () => {
    vi.useFakeTimers()
    const { session } = setup()
    await session.start()
    spawnOptions?.onReplay?.(true)
    session.input('\x1b[?62c')
    session.signal({ type: 'bell' })
    // An old "needs you" from the history was answered long ago.
    session.signal({ type: 'status', payload: 'state=blocked' })
    session.signal({ type: 'title', text: '✦ Working… (shop)' })
    spawnOptions?.onReplay?.(false)
    session.signal({ type: 'status', payload: 'state=working' })
    session.input('ls')
    await vi.runAllTimersAsync()
    vi.useRealTimers()
    expect(ptyWrite).toHaveBeenCalledExactlyOnceWith(ID, 'ls', false)
    expect(agentSignals).toHaveBeenCalledExactlyOnceWith(ID, [
      { type: 'title', text: '✦ Working… (shop)' },
      { type: 'status', payload: 'state=working' },
    ])
  })

  it('draws output and acks it in steps', async () => {
    const { renderer, session } = setup()
    await session.start()
    const half = new Uint8Array(TERMINAL_ACK_STEP_BYTES / 2)
    spawnOptions?.onOutput(half)
    expect(renderer.written).toEqual([half])
    expect(ptyAck).not.toHaveBeenCalled()
    spawnOptions?.onOutput(half)
    expect(ptyAck).toHaveBeenCalledExactlyOnceWith(ID, TERMINAL_ACK_STEP_BYTES)
  })

  it('output drawn before the start finished is acknowledged once it runs', async () => {
    const { session } = setup()
    vi.mocked(ptySpawn).mockImplementation(async (options) => {
      spawnOptions = options
      // A long replay streams before `pty_spawn` returns.
      options.onOutput(new Uint8Array(TERMINAL_ACK_STEP_BYTES))
      options.onOutput(new Uint8Array(TERMINAL_ACK_STEP_BYTES))
      return ID
    })
    await session.start()
    expect(ptyAck).toHaveBeenCalledExactlyOnceWith(ID, 2 * TERMINAL_ACK_STEP_BYTES)
  })

  it('sends input and binary input', async () => {
    const { session } = setup()
    session.input('x') // before start: dropped
    await session.start()
    session.input('ls\r')
    session.inputBinary('\x1b[M')
    await vi.waitFor(() => expect(ptyWrite).toHaveBeenCalledTimes(2))
    expect(ptyWrite).toHaveBeenNthCalledWith(1, ID, 'ls\r', false)
    expect(ptyWrite).toHaveBeenNthCalledWith(2, ID, '\x1b[M', true)
  })

  it('sends input one call at a time, so nothing overtakes', async () => {
    const { session } = setup()
    await session.start()
    let finish: () => void = () => {}
    vi.mocked(ptyWrite).mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    session.input('a')
    session.input('b')
    session.input('c')
    await Promise.resolve()
    expect(ptyWrite).toHaveBeenCalledExactlyOnceWith(ID, 'a', false)
    finish()
    await vi.waitFor(() => expect(ptyWrite).toHaveBeenLastCalledWith(ID, 'bc', false))
  })

  it('sends agent signals of the session, also ones seen before its id is known', async () => {
    const { session } = setup()
    const early = { type: 'status', payload: 'state=working' } as const
    session.signal(early)
    await session.start()
    session.signal({ type: 'bell' })
    await vi.waitFor(() =>
      expect(agentSignals).toHaveBeenCalledExactlyOnceWith(ID, [early, { type: 'bell' }]),
    )
  })

  it('resizes the PTY after fitting', async () => {
    const { renderer, session } = setup()
    await session.start()
    renderer.fitResult = { cols: 50, rows: 10 }
    session.resize()
    expect(ptyResize).toHaveBeenCalledWith(ID, 50, 10)
  })

  it('sends a size that changed while the shell started', async () => {
    const { renderer, session } = setup()
    vi.mocked(ptySpawn).mockImplementation(async () => {
      renderer.fitResult = { cols: 60, rows: 20 }
      session.resize()
      return ID
    })
    await session.start()
    expect(ptyResize).toHaveBeenCalledExactlyOnceWith(ID, 60, 20)
  })

  it('sends no size when it did not change while starting', async () => {
    const { session } = setup()
    await session.start()
    expect(ptyResize).not.toHaveBeenCalled()
  })

  it('reports only its own exit and stops listening', async () => {
    const { session, onExit } = setup()
    await session.start()
    emitExit({ sessionId: OTHER, code: 0, signal: null, lost: false, moved: false })
    expect(onExit).not.toHaveBeenCalled()
    emitExit({ sessionId: ID, code: 2, signal: null, lost: false, moved: false })
    expect(onExit).toHaveBeenCalledWith({
      sessionId: ID,
      code: 2,
      signal: null,
      lost: false,
      moved: false,
    })
    expect(stopListening).toHaveBeenCalled()
    expect(session.running).toBe(false)
    session.input('ignored')
    expect(ptyWrite).not.toHaveBeenCalled()
  })

  it('catches an exit that arrives before spawn returns', async () => {
    vi.mocked(ptySpawn).mockImplementation(async () => {
      emitExit({ sessionId: ID, code: 127, signal: null, lost: false, moved: false })
      return ID
    })
    const { session, onExit } = setup()
    await session.start()
    expect(onExit).toHaveBeenCalledWith({
      sessionId: ID,
      code: 127,
      signal: null,
      lost: false,
      moved: false,
    })
  })

  it('dispose kills a running shell', async () => {
    const { session } = setup()
    await session.start()
    session.dispose()
    expect(ptyKill).toHaveBeenCalledWith(ID)
    expect(stopListening).toHaveBeenCalled()
  })

  it('a tab closed while it gets ready starts no shell and keeps no listener', async () => {
    let ready: () => void = () => {}
    vi.mocked(onPtyExit).mockImplementation(
      (handler) =>
        new Promise((resolve) => {
          emitExit = handler
          ready = () => resolve(stopListening)
        }),
    )
    const { session } = setup()
    const starting = session.start()
    session.dispose()
    ready()
    await starting
    expect(ptySpawn).not.toHaveBeenCalled()
    expect(stopListening).toHaveBeenCalled()
  })

  it('a failed spawn is reported once, with a plain title', async () => {
    vi.mocked(ptySpawn).mockRejectedValue({ code: 'pty_spawn_failed', message: 'no shell' })
    const { session, onError } = setup()
    await session.start()
    expect(onError).toHaveBeenCalledExactlyOnceWith("Couldn't start the terminal", {
      code: 'pty_spawn_failed',
      message: 'no shell',
    })
    expect(session.running).toBe(false)
  })

  it('write errors after exit are not shown as popups', async () => {
    vi.mocked(ptyWrite).mockRejectedValue({ code: 'pty_not_found', message: 'gone' })
    const { session, onError } = setup()
    await session.start()
    session.input('a')
    emitExit({ sessionId: ID, code: 0, signal: null, lost: false, moved: false })
    await Promise.resolve()
    await Promise.resolve()
    expect(onError).not.toHaveBeenCalled()
  })
})
