import { Channel } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { AgentSetup } from './agents'
import { call, guard } from './invoke'
import type { Location, SessionId } from './types'

/** Rust command names for the `pty` domain (src-tauri/src/commands/pty.rs). */
export const PTY_COMMANDS = {
  spawn: 'pty_spawn',
  write: 'pty_write',
  resize: 'pty_resize',
  ack: 'pty_ack',
  kill: 'pty_kill',
  detach: 'pty_detach',
  foreground: 'pty_foreground',
} as const

/** Event sent when a session's program has ended (src-tauri/src/events.rs). */
export const PTY_EXIT_EVENT = 'pty://exit'

/** Event sent when a session's foreground program changes (src-tauri/src/events.rs). */
export const PTY_FOREGROUND_EVENT = 'pty://foreground'

/** The program in a terminal's foreground (Rust: `core_pty::ForegroundProcess`). */
export interface ForegroundProcess {
  /** null: it runs on a server. */
  pid: number | null
  /** Short name for labels: `bash`, `claude`, `vim`. */
  name: string
  /** The session's own shell is in front (nothing else runs). */
  isShell: boolean
}

/** Payload of `pty://foreground` (Rust: `PtyForegroundPayload`). */
export interface PtyForeground {
  sessionId: SessionId
  /** null when it can't be found. */
  process: ForegroundProcess | null
}

/** Payload of `pty://exit` (Rust: `PtyExitPayload`). */
export interface PtyExit {
  sessionId: SessionId
  /** Exit code; not meaningful when `signal` is set. */
  code: number
  /** Signal name if the program was killed by one, e.g. "Hangup". */
  signal: string | null
  /** The connection to the server broke; how the program ended is not known. */
  lost: boolean
  /** Another app shows this terminal now; its program runs on. */
  moved: boolean
}

export interface PtySpawnOptions {
  location: Location
  /** Absolute start folder; null = home folder. */
  cwd: string | null
  cols: number
  rows: number
  /** Install or update an agent instead of only starting the shell. */
  setup?: AgentSetup | null
  /** On a server: with the helper, so that it outlives the connection. */
  keepRunning?: boolean
  /** On a server: show this running terminal instead of starting one. */
  attach?: SessionId | null
  /** Raw output bytes, in order, already batched by Rust. */
  onOutput: (data: Uint8Array) => void
  /** true: old output is shown again from here on, until false. In order with the output. */
  onReplay?: (replay: boolean) => void
}

/** Start the user's shell. Output arrives through `onOutput` until exit. */
export function ptySpawn(options: PtySpawnOptions): Promise<SessionId> {
  // Raw channel messages arrive as ArrayBuffer (Rust sends InvokeResponseBody::Raw).
  const channel = new Channel<ArrayBuffer | { replay: boolean }>((message) => {
    if ('replay' in message) options.onReplay?.(message.replay)
    else options.onOutput(new Uint8Array(message))
  })
  return call<SessionId>(PTY_COMMANDS.spawn, {
    request: {
      location: options.location,
      cwd: options.cwd,
      cols: options.cols,
      rows: options.rows,
      setup: options.setup ?? null,
      keepRunning: options.keepRunning ?? false,
      attach: options.attach ?? null,
    },
    onOutput: channel,
  })
}

/**
 * Keyboard input / pasted text. With `binary`, each char of `data` is one raw byte
 * (xterm.js `onBinary`), otherwise the text is sent as UTF-8.
 */
export function ptyWrite(sessionId: SessionId, data: string, binary = false): Promise<void> {
  return call<void>(PTY_COMMANDS.write, { sessionId, data, binary })
}

export function ptyResize(sessionId: SessionId, cols: number, rows: number): Promise<void> {
  return call<void>(PTY_COMMANDS.resize, { sessionId, cols, rows })
}

/** Tell Rust the renderer has drawn `bytes` of output (flow control). */
export function ptyAck(sessionId: SessionId, bytes: number): Promise<void> {
  return call<void>(PTY_COMMANDS.ack, { sessionId, bytes })
}

/** End the session's program. `pty://exit` follows. */
export function ptyKill(sessionId: SessionId): Promise<void> {
  return call<void>(PTY_COMMANDS.kill, { sessionId })
}

/** Stop showing a terminal. With the helper its program runs on, else it ends. */
export function ptyDetach(sessionId: SessionId): Promise<void> {
  return call<void>(PTY_COMMANDS.detach, { sessionId })
}

/** Listen for ended sessions. Resolves to a function that stops listening. */
export function onPtyExit(handler: (exit: PtyExit) => void): Promise<() => void> {
  return guard(() => listen<PtyExit>(PTY_EXIT_EVENT, (event) => handler(event.payload)))
}

/** The program in the session's foreground right now (null if unknown). */
export function ptyForeground(sessionId: SessionId): Promise<ForegroundProcess | null> {
  return call<ForegroundProcess | null>(PTY_COMMANDS.foreground, { sessionId })
}

/** Listen for foreground program changes. Resolves to a function that stops listening. */
export function onPtyForeground(handler: (change: PtyForeground) => void): Promise<() => void> {
  return guard(() => listen<PtyForeground>(PTY_FOREGROUND_EVENT, (event) => handler(event.payload)))
}
