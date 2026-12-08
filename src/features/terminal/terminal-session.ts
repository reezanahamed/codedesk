import { TERMINAL_ACK_STEP_BYTES } from '../../lib/constants'
import type { AgentSetup, AgentSignal } from '../../lib/ipc/agents'
import {
  onPtyExit,
  ptyAck,
  ptyDetach,
  ptyKill,
  ptyResize,
  ptySpawn,
  ptyWrite,
  type PtyExit,
} from '../../lib/ipc/pty'
import type { AppError, Location, SessionId } from '../../lib/ipc/types'
import { AckCounter } from './ack-counter'
import type { TerminalRenderer, TerminalSize } from './renderer/types'
import { SignalQueue } from './signal-queue'

export interface TerminalSessionOptions {
  location: Location
  /** Absolute start folder; null = home. */
  cwd: string | null
  /** Run this install / update first. */
  setup?: AgentSetup | null
  /** See `PtySpawnOptions`. */
  keepRunning?: boolean
  attach?: SessionId | null
  /** The shell is running (gives its session id). */
  onStarted?: (sessionId: SessionId) => void
  onExit: (exit: PtyExit) => void
  /** An IPC call failed; `title` says what in plain words. */
  onError: (title: string, error: AppError) => void
}

type State = 'idle' | 'starting' | 'running' | 'exited' | 'disposed'

/**
 * One shell process connected to a renderer: output → renderer (with flow
 * control acks), input → PTY, size → PTY, exit → `onExit`. Single use: after
 * the program exits, make a new session for a new shell.
 */
export class TerminalSession {
  #renderer: TerminalRenderer
  #options: TerminalSessionOptions
  #state: State = 'idle'
  #id: SessionId | null = null
  /** Exits that arrived before `pty_spawn` returned our id (fast-failing shells). */
  #earlyExits: PtyExit[] = []
  #stopListening: (() => void) | null = null
  #signals = new SignalQueue()
  /** Input not sent yet: one call at a time, so nothing overtakes. */
  #input: { data: string; binary: boolean }[] = []
  #sendingInput = false
  /** Old output is drawn: its questions were answered long ago, its bells have rung. */
  #replay = false
  /** Bytes drawn before `pty_spawn` returned (a replay streams first). */
  #drawnEarly = 0

  constructor(renderer: TerminalRenderer, options: TerminalSessionOptions) {
    this.#renderer = renderer
    this.#options = options
  }

  get running(): boolean {
    return this.#state === 'running'
  }

  /** Spawn the shell at the renderer's current size. */
  async start(): Promise<void> {
    if (this.#state !== 'idle') return
    this.#state = 'starting'
    try {
      this.#stopListening = await onPtyExit((exit) => this.#handleExit(exit))
      if (this.#isDisposed()) {
        // Closed while it got ready: no shell for a tab that is gone.
        this.#stop()
        return
      }
      const size = this.#renderer.fit() ?? this.#renderer.size
      const ack = new AckCounter(TERMINAL_ACK_STEP_BYTES, (bytes) => this.#ack(bytes))
      const id = await ptySpawn({
        location: this.#options.location,
        cwd: this.#options.cwd,
        ...size,
        setup: this.#options.setup,
        keepRunning: this.#options.keepRunning,
        attach: this.#options.attach,
        // Counts from where the renderer is, not from when the message comes.
        onReplay: (replay) => this.#renderer.write('', () => (this.#replay = replay)),
        onOutput: (data) => this.#renderer.write(data, () => ack.drawn(data.length)),
      })
      this.#id = id
      if (this.#isDisposed()) {
        // Unmounted while starting: don't leave the shell running. One that ran before
        // was not ended by anybody.
        void (this.#options.attach ? ptyDetach(id) : ptyKill(id)).catch(() => {})
        this.#stop()
        return
      }
      this.#state = 'running'
      // Output drawn before the id came back (a long replay) is acknowledged now.
      const drawnEarly = this.#drawnEarly
      this.#drawnEarly = 0
      if (drawnEarly > 0) this.#ack(drawnEarly)
      // A resize while the shell started found no session to tell.
      const now = this.#renderer.size
      if (now.cols !== size.cols || now.rows !== size.rows) this.#sendSize(now)
      this.#options.onStarted?.(id)
      this.#signals.start(id)
      const early = this.#earlyExits.find((exit) => exit.sessionId === id)
      this.#earlyExits = []
      if (early) this.#handleExit(early)
    } catch (error) {
      const disposed = this.#isDisposed()
      this.#state = 'exited'
      this.#stop()
      if (!disposed) this.#options.onError("Couldn't start the terminal", error as AppError)
    }
  }

  /** Text typed or pasted in the renderer. */
  input(data: string): void {
    this.#send(data, false)
  }

  /** Raw bytes from the renderer (binary string). */
  inputBinary(data: string): void {
    this.#send(data, true)
  }

  /** The output had an agent signal (status report, bell…). */
  signal(signal: AgentSignal): void {
    // Old output says nothing about what an agent does now; only the title is current.
    if (this.#replay && signal.type !== 'title') return
    this.#signals.push(signal)
  }

  /** Re-fit the renderer and tell the PTY the new size. */
  resize(): void {
    const size = this.#renderer.fit()
    if (size) this.#sendSize(size)
  }

  /** Stop listening and end the shell if it is still running. */
  dispose(): void {
    const wasRunning = this.#state === 'running'
    this.#state = 'disposed'
    this.#stop()
    if (wasRunning && this.#id) void ptyKill(this.#id).catch(() => {})
  }

  #sendSize(size: TerminalSize): void {
    if (this.#state !== 'running' || !this.#id) return
    ptyResize(this.#id, size.cols, size.rows).catch((error: AppError) =>
      this.#reportIfRunning(error),
    )
  }

  #send(data: string, binary: boolean): void {
    if (this.#state !== 'running' || !this.#id || this.#replay) return
    const last = this.#input.at(-1)
    if (last && last.binary === binary) last.data += data
    else this.#input.push({ data, binary })
    if (!this.#sendingInput) void this.#sendInput(this.#id)
  }

  async #sendInput(id: SessionId): Promise<void> {
    this.#sendingInput = true
    for (let next = this.#input.shift(); next; next = this.#input.shift()) {
      try {
        await ptyWrite(id, next.data, next.binary)
      } catch (error) {
        this.#reportIfRunning(error as AppError)
      }
    }
    this.#sendingInput = false
  }

  #ack(bytes: number): void {
    if (this.#state === 'starting') {
      // No id yet: Rust still counts these bytes, so they must be acknowledged later.
      this.#drawnEarly += bytes
      return
    }
    if (!this.#id || this.#state !== 'running') return
    // Fails only when the session just ended — nothing to do then.
    ptyAck(this.#id, bytes).catch(() => {})
  }

  #handleExit(exit: PtyExit): void {
    if (this.#state === 'starting' && this.#id === null) {
      this.#earlyExits.push(exit)
      return
    }
    if (exit.sessionId !== this.#id || this.#state !== 'running') return
    this.#state = 'exited'
    this.#stop()
    this.#options.onExit(exit)
  }

  #reportIfRunning(error: AppError): void {
    // After exit, writes fail with "not found" — expected, not worth a popup.
    if (this.#state === 'running') this.#options.onError('Terminal input failed', error)
  }

  /** A method, not an inline check: `dispose()` may run during an `await`, which
   * TypeScript's narrowing of `#state` can't see. */
  #isDisposed(): boolean {
    return this.#state === 'disposed'
  }

  #stop(): void {
    this.#stopListening?.()
    this.#stopListening = null
    this.#signals.stop()
    this.#input = []
  }
}
