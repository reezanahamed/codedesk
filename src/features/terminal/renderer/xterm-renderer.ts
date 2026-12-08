import { FitAddon } from '@xterm/addon-fit'
import { SearchAddon, type ISearchOptions } from '@xterm/addon-search'
import { Unicode11Addon } from '@xterm/addon-unicode11'
import { WebLinksAddon } from '@xterm/addon-web-links'
import { WebglAddon } from '@xterm/addon-webgl'
import { Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'
import { TERMINAL_DEFAULT_SIZE } from '../../../lib/constants'
import { clipTitle, watchAgentSignals } from './agent-signals'
import { FileLinkProvider } from './file-link-provider'
import { startGpuRenderer } from './gpu'
import { deviceRowHeight, lineHeightRatio, NATURAL_LINE_HEIGHT } from './line-height'
import { preferredBackend } from './renderer-choice'
import { fontOf, sameFont, type TerminalFont } from '../terminal-look'
import type {
  RenderBackend,
  RendererCallbacks,
  TerminalLook,
  TerminalRenderer,
  TerminalSize,
} from './types'
import { buildFindDecorations, buildTerminalTheme, type TokenReader } from './xterm-theme'

/** Unicode version for character widths (emoji, CJK) from the unicode11 addon. */
const UNICODE_VERSION = '11'

/** Wait until the terminal font is ready (no-op where the API is missing). */
async function waitForFont({ fontSize, fontFamily }: TerminalLook): Promise<void> {
  try {
    await document.fonts?.load(`${fontSize}px ${fontFamily}`)
  } catch (error) {
    console.warn('Terminal font did not load; using a fallback font', error)
  }
}

/** The next frame: xterm has drawn with the new font by then. */
function nextFrame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()))
}

/** xterm.js 6 implementation of the renderer adapter. */
export class XtermRenderer implements TerminalRenderer {
  #term: Terminal
  #fit = new FitAddon()
  #search = new SearchAddon()
  #findOptions: ISearchOptions
  #callbacks: RendererCallbacks
  #backend: RenderBackend = 'dom'
  #disposeGpu = () => {}
  #disposed = false
  #look: TerminalLook
  /** Reads the design tokens (the theme again when the accent changes). */
  readonly #read: TokenReader
  /** The font the terminal really uses (set when a change has finished). */
  #fontApplied: TerminalFont | null = null
  /** `VITE_TERMINAL_RENDERER`: wins over the GPU setting. */
  #override: RenderBackend | undefined
  #host: HTMLElement | null = null

  constructor(
    callbacks: RendererCallbacks,
    readToken: TokenReader,
    look: TerminalLook,
    override?: RenderBackend,
  ) {
    this.#callbacks = callbacks
    this.#look = look
    this.#read = readToken
    this.#override = override
    this.#findOptions = { decorations: buildFindDecorations(readToken) }
    this.#term = new Terminal({
      fontFamily: look.fontFamily,
      fontSize: look.fontSize,
      // Until `open` can measure the font.
      lineHeight: NATURAL_LINE_HEIGHT,
      ...TERMINAL_DEFAULT_SIZE,
      theme: buildTerminalTheme(readToken, look.accent),
      scrollback: look.scrollback,
      cursorStyle: look.cursorStyle,
      cursorBlink: false,
      // Needed for `unicode.activeVersion` (unicode11 addon).
      allowProposedApi: true,
      // Box-drawing / block characters drawn by xterm itself line up perfectly.
      customGlyphs: true,
      // Wide glyphs (some icons, Nerd Font symbols) shrink to their cell instead
      // of overlapping the next one.
      rescaleOverlappingGlyphs: true,
      // OSC 8 hyperlinks open like plain links: on a click, web links only, in the
      // system browser (xterm's own handler would try a window inside the app).
      linkHandler: { activate: (_event, uri) => callbacks.onLink(uri) },
    })
    this.#term.onData((data) => callbacks.onData(data))
    this.#term.onBinary((data) => callbacks.onBinary(data))
    this.#term.onTitleChange((title) => callbacks.onTitleChange?.(clipTitle(title)))
    watchAgentSignals(this.#term, (signal) => callbacks.onAgentSignal?.(signal))
    this.#search.onDidChangeResults(({ resultIndex, resultCount }) =>
      callbacks.onFindResults?.({ index: resultIndex, count: resultCount }),
    )
  }

  get backend(): RenderBackend {
    return this.#backend
  }

  get size(): TerminalSize {
    return { cols: this.#term.cols, rows: this.#term.rows }
  }

  async open(host: HTMLElement): Promise<void> {
    // xterm measures the cell size once at open: with a fallback font still in
    // place, every cell would be the wrong width.
    const look = this.#look
    await waitForFont(look)
    if (this.#disposed) return
    this.#term.open(host)
    this.#host = host
    this.#applyLineHeight(host)
    this.#fontApplied = fontOf(look)
    this.#term.loadAddon(this.#fit)
    this.#term.loadAddon(this.#search)
    this.#term.loadAddon(new Unicode11Addon())
    this.#term.unicode.activeVersion = UNICODE_VERSION
    this.#term.loadAddon(new WebLinksAddon((_event, uri) => this.#callbacks.onLink(uri)))
    // After the web links: their links win where both match.
    const { fileLinks } = this.#callbacks
    if (fileLinks) this.#term.registerLinkProvider(new FileLinkProvider(this.#term, fileLinks))
    if (preferredBackend(this.#override, this.#look.gpu) === 'webgl') this.#startGpu()
    this.#callbacks.onBackendChange?.(this.#backend)
  }

  async applyLook(look: TerminalLook): Promise<void> {
    const before = this.#look
    this.#look = look
    const options = this.#term.options
    if (look.cursorStyle !== before.cursorStyle) options.cursorStyle = look.cursorStyle
    if (look.scrollback !== before.scrollback) options.scrollback = look.scrollback
    if (look.accent !== before.accent) options.theme = buildTerminalTheme(this.#read, look.accent)
    // Not open yet: `open` uses the new look.
    const host = this.#host
    if (!host) return
    if (look.gpu !== before.gpu) this.#switchBackend()
    // Against the font really applied, not the last look: a change that was
    // cut short by a newer call must still be finished (review v0.6.0 #1).
    if (this.#fontApplied && sameFont(look, this.#fontApplied)) return
    await waitForFont(look)
    // Disposed, or a newer change came while the font loaded.
    if (this.#disposed || this.#look !== look) return
    options.lineHeight = NATURAL_LINE_HEIGHT
    options.fontFamily = look.fontFamily
    options.fontSize = look.fontSize
    await nextFrame()
    if (this.#disposed || this.#look !== look) return
    this.#applyLineHeight(host)
    this.#fontApplied = fontOf(look)
  }

  /** The GPU setting changed: WebGL on or off. */
  #switchBackend(): void {
    const wanted = preferredBackend(this.#override, this.#look.gpu)
    if (wanted === this.#backend) return
    if (wanted === 'webgl') this.#startGpu()
    else {
      this.#disposeGpu()
      this.#disposeGpu = () => {}
      this.#backend = 'dom'
    }
    this.#callbacks.onBackendChange?.(this.#backend)
  }

  #startGpu(): void {
    const gpu = startGpuRenderer({
      create: () => new WebglAddon(),
      load: (addon) => this.#term.loadAddon(addon),
      onFallback: () => {
        this.#backend = 'dom'
        this.#disposeGpu = () => {}
        this.#callbacks.onBackendChange?.('dom')
      },
    })
    this.#backend = gpu.backend
    this.#disposeGpu = gpu.dispose
  }

  /** Rows as high as the design says. Call right after xterm opened at line height 1. */
  #applyLineHeight(host: HTMLElement): void {
    // xterm sets this height itself, so it is right for a hidden host too.
    const screen = host.querySelector<HTMLElement>('.xterm-screen')
    const dpr = window.devicePixelRatio
    const natural = deviceRowHeight(parseFloat(screen?.style.height ?? ''), this.#term.rows, dpr)
    this.#term.options.lineHeight = lineHeightRatio(this.#look.lineHeightPx, natural, dpr)
  }

  write(data: Uint8Array | string, done?: () => void): void {
    this.#term.write(data, done)
  }

  fit(): TerminalSize | null {
    // `proposeDimensions` is undefined (or NaN) while the host is hidden.
    const proposed = this.#fit.proposeDimensions()
    if (!proposed || !Number.isFinite(proposed.cols) || !Number.isFinite(proposed.rows)) {
      return null
    }
    if (proposed.cols < 1 || proposed.rows < 1) return null
    this.#fit.fit()
    return this.size
  }

  focus(): void {
    this.#term.focus()
  }

  hasSelection(): boolean {
    return this.#term.hasSelection()
  }

  getSelection(): string {
    return this.#term.getSelection()
  }

  paste(text: string): void {
    this.#term.paste(text)
  }

  isBracketedPasteMode(): boolean {
    return this.#term.modes.bracketedPasteMode
  }

  findNext(term: string, incremental = false): boolean {
    return this.#search.findNext(term, { ...this.#findOptions, incremental })
  }

  findPrevious(term: string): boolean {
    return this.#search.findPrevious(term, this.#findOptions)
  }

  clearFind(): void {
    this.#search.clearDecorations()
    this.#term.clearSelection()
  }

  dispose(): void {
    this.#disposed = true
    this.#disposeGpu()
    this.#term.dispose()
  }
}
