import type {
  RenderBackend,
  RendererCallbacks,
  TerminalLook,
  TerminalRenderer,
  TerminalSize,
} from './types'

const NO_CALLBACKS: RendererCallbacks = { onData: () => {}, onBinary: () => {}, onLink: () => {} }

/**
 * Test double for `TerminalRenderer` (jsdom has no canvas/WebGL, so the real
 * xterm renderer can't run in unit tests). Records what it was asked to do.
 */
export class FakeRenderer implements TerminalRenderer {
  /** The most recently created instance (components create their own). */
  static last: FakeRenderer | null = null
  /** Every instance, oldest first (several tabs = several renderers). */
  static all: FakeRenderer[] = []

  backend: RenderBackend = 'dom'
  size: TerminalSize = { cols: 80, rows: 24 }
  /** What `fit()` returns next (null = host hidden). */
  fitResult: TerminalSize | null = { cols: 100, rows: 30 }
  focused = 0
  written: (Uint8Array | string)[] = []
  pasted: string[] = []
  finds: { term: string; direction: 'next' | 'previous'; incremental: boolean }[] = []
  selection = ''
  bracketedPaste = false
  opened = false
  disposed = false
  callbacks: RendererCallbacks
  /** The look it was made with, then each one applied. */
  looks: TerminalLook[] = []

  constructor(
    callbacks: RendererCallbacks = NO_CALLBACKS,
    _readToken?: unknown,
    look?: TerminalLook,
  ) {
    this.callbacks = callbacks
    if (look) this.looks.push(look)
    FakeRenderer.last = this
    FakeRenderer.all.push(this)
  }

  async applyLook(look: TerminalLook): Promise<void> {
    this.looks.push(look)
  }

  async open(): Promise<void> {
    this.opened = true
  }

  write(data: Uint8Array | string, done?: () => void): void {
    this.written.push(data)
    done?.()
  }

  fit(): TerminalSize | null {
    if (this.fitResult) this.size = this.fitResult
    return this.fitResult
  }

  focus(): void {
    this.focused++
  }

  hasSelection(): boolean {
    return this.selection !== ''
  }

  getSelection(): string {
    return this.selection
  }

  /** Like xterm: pasting produces input data. */
  paste(text: string): void {
    this.pasted.push(text)
    this.callbacks.onData(text)
  }

  isBracketedPasteMode(): boolean {
    return this.bracketedPaste
  }

  findNext(term: string, incremental = false): boolean {
    this.finds.push({ term, direction: 'next', incremental })
    return true
  }

  findPrevious(term: string): boolean {
    this.finds.push({ term, direction: 'previous', incremental: false })
    return true
  }

  clearFind(): void {}

  dispose(): void {
    this.disposed = true
  }
}
