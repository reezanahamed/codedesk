import type { TokenName } from './theme'

/**
 * Sizes that follow Settings → Terminal → Font size ("Terminal, file list and
 * viewer"). The design values in tokens.css are for the default size; all of
 * them grow and shrink by the same factor.
 */
export const TEXT_SIZE_TOKENS = [
  'terminal-font-size',
  'terminal-line-height',
  'file-row-font-size',
  'file-row-height',
  'viewer-font-size',
  'viewer-line-height',
] as const satisfies readonly TokenName[]

export type TextSizeToken = (typeof TEXT_SIZE_TOKENS)[number]
/** px value of each size token. */
export type TextSizes = Record<TextSizeToken, number>

/** Font sizes snap to half pixels, row heights to whole ones (crisp lines). */
const FONT_SIZE_STEP = 0.5
const FONT_TOKENS: ReadonlySet<TextSizeToken> = new Set([
  'terminal-font-size',
  'file-row-font-size',
  'viewer-font-size',
])

/** The design values (read with `readTokenPx`, so 0 where CSS isn't loaded, e.g. tests). */
export function readBaseTextSizes(readPx: (name: TokenName) => number): TextSizes {
  return Object.fromEntries(TEXT_SIZE_TOKENS.map((name) => [name, readPx(name)])) as TextSizes
}

/** Every size scaled so that the terminal font is `fontSize` px. */
export function scaleTextSizes(base: TextSizes, fontSize: number): TextSizes {
  const designSize = base['terminal-font-size']
  const factor = designSize > 0 ? fontSize / designSize : 1
  const scale = (name: TextSizeToken) => {
    const value = base[name] * factor
    return FONT_TOKENS.has(name)
      ? Math.round(value / FONT_SIZE_STEP) * FONT_SIZE_STEP
      : Math.round(value)
  }
  return Object.fromEntries(TEXT_SIZE_TOKENS.map((name) => [name, scale(name)])) as TextSizes
}

/**
 * Put the sizes on `element` (default `body`). Not on `:root`, where tokens.css
 * keeps the design values that `readBaseTextSizes` reads.
 */
export function applyTextSizes(sizes: TextSizes, element: HTMLElement = document.body): void {
  for (const name of TEXT_SIZE_TOKENS) {
    if (sizes[name] > 0) element.style.setProperty(`--${name}`, `${sizes[name]}px`)
  }
}
