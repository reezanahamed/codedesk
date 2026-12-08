import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  onPtyExit,
  onPtyForeground,
  PTY_COMMANDS,
  PTY_EXIT_EVENT,
  PTY_FOREGROUND_EVENT,
  ptyAck,
  ptyForeground,
  ptyKill,
  ptyResize,
  ptySpawn,
  ptyWrite,
  type PtyExit,
  type PtyForeground,
} from './pty'
import type { SessionId } from './types'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  // Keeps the message handler so tests can play the Rust side.
  Channel: class {
    constructor(public onmessage: (message: unknown) => void) {}
  },
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

const invokeMock = vi.mocked(invoke)
const id = '7f0c1d9e-0000-4000-8000-000000000001' as SessionId

describe('ipc/pty', () => {
  // Braces matter: a function returned from beforeEach runs as a cleanup hook.
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('ptySpawn sends the request with a channel and turns raw messages into bytes', async () => {
    invokeMock.mockResolvedValue(id)
    const onOutput = vi.fn()
    const onReplay = vi.fn()
    await expect(
      ptySpawn({ location: { kind: 'local' }, cwd: null, cols: 80, rows: 24, onOutput, onReplay }),
    ).resolves.toBe(id)
    const [command, args] = invokeMock.mock.calls[0] ?? []
    expect(command).toBe(PTY_COMMANDS.spawn)
    const { request, onOutput: channel } = args as {
      request: unknown
      onOutput: { onmessage: (m: ArrayBuffer | { replay: boolean }) => void }
    }
    expect(request).toEqual({
      location: { kind: 'local' },
      cwd: null,
      cols: 80,
      rows: 24,
      setup: null,
      keepRunning: false,
      attach: null,
    })
    channel.onmessage(new Uint8Array([104, 105]).buffer)
    expect(onOutput).toHaveBeenCalledWith(new Uint8Array([104, 105]))
    // Between the raw messages: old output starts or ends.
    channel.onmessage({ replay: true })
    expect(onReplay).toHaveBeenCalledExactlyOnceWith(true)
    expect(onOutput).toHaveBeenCalledOnce()
  })

  it('write / resize / ack / kill pass the session id and values', async () => {
    invokeMock.mockResolvedValue(null)
    await ptyWrite(id, 'ls\r')
    expect(invokeMock).toHaveBeenLastCalledWith(PTY_COMMANDS.write, {
      sessionId: id,
      data: 'ls\r',
      binary: false,
    })
    await ptyWrite(id, '\x1b[M', true)
    expect(invokeMock).toHaveBeenLastCalledWith(PTY_COMMANDS.write, {
      sessionId: id,
      data: '\x1b[M',
      binary: true,
    })
    await ptyResize(id, 120, 40)
    expect(invokeMock).toHaveBeenLastCalledWith(PTY_COMMANDS.resize, {
      sessionId: id,
      cols: 120,
      rows: 40,
    })
    await ptyAck(id, 4096)
    expect(invokeMock).toHaveBeenLastCalledWith(PTY_COMMANDS.ack, { sessionId: id, bytes: 4096 })
    await ptyKill(id)
    expect(invokeMock).toHaveBeenLastCalledWith(PTY_COMMANDS.kill, { sessionId: id })
  })

  it('errors come back as AppError', async () => {
    invokeMock.mockRejectedValue({ code: 'pty_not_found', message: 'gone' })
    await expect(ptyKill(id)).rejects.toEqual({ code: 'pty_not_found', message: 'gone' })
  })

  it('onPtyExit listens to pty://exit and passes the payload', async () => {
    const unlisten = vi.fn()
    let handler: ((event: { payload: PtyExit }) => void) | undefined
    vi.mocked(listen).mockImplementation(async (_name, h) => {
      handler = h as typeof handler
      return unlisten
    })
    const onExit = vi.fn()
    const stop = await onPtyExit(onExit)
    expect(listen).toHaveBeenCalledWith(PTY_EXIT_EVENT, expect.any(Function))
    const exit: PtyExit = { sessionId: id, code: 0, signal: null, lost: false, moved: false }
    handler?.({ payload: exit })
    expect(onExit).toHaveBeenCalledWith(exit)
    stop()
    expect(unlisten).toHaveBeenCalled()
  })
  it('ptyForeground asks for one session', async () => {
    const process = { pid: 9, name: 'vim', isShell: false }
    invokeMock.mockResolvedValue(process)
    await expect(ptyForeground(id)).resolves.toEqual(process)
    expect(invokeMock).toHaveBeenCalledWith(PTY_COMMANDS.foreground, { sessionId: id })
  })

  it('onPtyForeground listens to pty://foreground', async () => {
    let handler: ((event: { payload: PtyForeground }) => void) | undefined
    vi.mocked(listen).mockImplementation(async (_name, h) => {
      handler = h as typeof handler
      return () => {}
    })
    const onChange = vi.fn()
    await onPtyForeground(onChange)
    expect(listen).toHaveBeenCalledWith(PTY_FOREGROUND_EVENT, expect.any(Function))
    const change: PtyForeground = { sessionId: id, process: null }
    handler?.({ payload: change })
    expect(onChange).toHaveBeenCalledWith(change)
  })
})
