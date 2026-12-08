import type { AccentPreset } from '../../../lib/theme/theme'
/**
 * The terminal renderer adapter (decision #26). `TerminalView` only talks to this
 * interface, so xterm.js can be swapped for another renderer (e.g. ghostty-web)
 * without touching the rest.
 */

import type { AgentSignal } from '../../../lib/ipc/agents'
import type { FindResults } from '../../../lib/ui/types'

export interface TerminalSize {
  cols: number
  rows: number
}

/** How the terminal looks: from Settings → Terminal (and the scaled text sizes). */
export interface TerminalLook {
  /** CSS font stack, e.g. `"JetBrains Mono", ui-monospace, monospace`. */
  fontFamily: string
  fontSize: number
  /** Height of one row in px; `line-height.ts` turns it into xterm's ratio. */
  lineHeightPx: number
  cursorStyle: 'block' | 'bar' | 'underline'
  /** Lines kept for scrolling back. */
  scrollback: number
  /** Try WebGL; false = the DOM renderer. */
  gpu: boolean
  /** Settings → Look accent: the selection color (12.24). */
  accent: AccentPreset
}

/** How the screen is drawn: GPU (WebGL) or plain DOM (fallback). */
export type RenderBackend = 'webgl' | 'dom'

/** Paths in the output that open in the viewer. */
export interface FileLinks {
  /** Which candidate paths are real files: their path in the folder, or null. */
  find(paths: string[]): Promise<(string | null)[]>
  /** A file link was clicked (line and column are 1-based). */
  open(path: string, line: number | null, column: number | null): void
}

export interface RendererCallbacks {
  /** Text the user typed (or pasted, already wrapped for bracketed paste). */
  onData(data: string): void
  /** Raw bytes as a "binary string" (each char 0–255), e.g. old mouse reports. */
  onBinary(data: string): void
  /** A web link was clicked (Ctrl/Cmd not required). */
  onLink(url: string): void
  /** Makes file paths clickable; leave out when the tab has no folder. */
  fileLinks?: FileLinks
  /** The renderer switched backend (e.g. WebGL failed → DOM). */
  onBackendChange?(backend: RenderBackend): void
  /** The program set the window title (OSC 0 / OSC 2). */
  onTitleChange?(title: string): void
  /** The output had an escape sequence agents use (status, notification, bell…). */
  onAgentSignal?(signal: AgentSignal): void
  /** Find results changed (after `findNext` / `findPrevious` / output). */
  onFindResults?(results: FindResults): void
}

export interface TerminalRenderer {
  readonly backend: RenderBackend
  readonly size: TerminalSize
  /**
   * Change the look while running. Resolves when the new font is in use; the
   * caller then fits again (rows and columns change with the font).
   */
  applyLook(look: TerminalLook): Promise<void>
  /** Draw into `host` (call once). Async: fonts (or a WASM engine) may need loading. */
  open(host: HTMLElement): Promise<void>
  /** Draw program output. `done` runs once it has been processed (flow control). */
  write(data: Uint8Array | string, done?: () => void): void
  /** Fit to the host's size. Returns the new size, or null if the host is hidden. */
  fit(): TerminalSize | null
  focus(): void
  hasSelection(): boolean
  getSelection(): string
  /** Paste like typing: wrapped in bracketed-paste markers if the program asked. */
  paste(text: string): void
  /** Has the running program turned on bracketed paste (agents, modern shells)? */
  isBracketedPasteMode(): boolean
  /** `incremental`: the user is typing, so keep/extend the current match. */
  findNext(term: string, incremental?: boolean): boolean
  findPrevious(term: string): boolean
  clearFind(): void
  dispose(): void
}
