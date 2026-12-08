import type { IBuffer, IBufferRange, ILink, ILinkProvider, Terminal } from '@xterm/xterm'
import { FILE_LINK_MAX_CANDIDATES, FILE_LINK_MAX_LINE_CHARS } from '../../../lib/constants'
import { findPathCandidates, pickLinks } from '../path-links'
import type { FileLinks } from './types'

/** Screen cell of one character (0-based buffer position, `width` 1 or 2). */
interface Cell {
  x: number
  y: number
  width: number
}

export interface LogicalLine {
  text: string
  /** One entry per UTF-16 unit of `text`. */
  cells: Cell[]
}

/** The whole line around row `y` (0-based): rows that only wrapped are joined. */
export function readLogicalLine(buffer: IBuffer, y: number): LogicalLine {
  let first = y
  let rows = 0
  const rowLength = buffer.getLine(y)?.length ?? 0
  const maxRows = Math.ceil(FILE_LINK_MAX_LINE_CHARS / Math.max(1, rowLength))
  while (first > 0 && buffer.getLine(first)?.isWrapped && rows++ < maxRows) first--

  let text = ''
  const cells: Cell[] = []
  const reused = buffer.getNullCell()
  for (let row = first; row <= y + maxRows; row++) {
    const line = buffer.getLine(row)
    if (!line || (row > first && !line.isWrapped)) break
    for (let x = 0; x < line.length; x++) {
      const cell = line.getCell(x, reused)
      const width = cell?.getWidth() ?? 0
      if (!cell || width === 0) continue // Second half of a wide character.
      const chars = cell.getChars() || ' '
      text += chars
      for (let i = 0; i < chars.length; i++) cells.push({ x, y: row, width })
    }
  }
  return { text, cells }
}

/** xterm ranges are 1-based and include the last cell. */
function toRange(cells: Cell[], start: number, end: number): IBufferRange | null {
  const from = cells[start]
  const to = cells[end - 1]
  if (!from || !to) return null
  return { start: { x: from.x + 1, y: from.y + 1 }, end: { x: to.x + to.width, y: to.y + 1 } }
}

/**
 * Makes existing files in the output clickable (`src/a.ts:12:5`). xterm asks for
 * the links of a row when the mouse is over it, so nothing runs while output streams.
 */
export class FileLinkProvider implements ILinkProvider {
  readonly #terminal: Pick<Terminal, 'buffer'>
  readonly #links: FileLinks

  constructor(terminal: Pick<Terminal, 'buffer'>, links: FileLinks) {
    this.#terminal = terminal
    this.#links = links
  }

  provideLinks(row: number, callback: (links: ILink[] | undefined) => void): void {
    const { text, cells } = readLogicalLine(this.#terminal.buffer.active, row - 1)
    const candidates = findPathCandidates(text).slice(0, FILE_LINK_MAX_CANDIDATES)
    if (candidates.length === 0) {
      callback(undefined)
      return
    }
    this.#links
      .find(candidates.map((candidate) => candidate.path))
      .then((found) => {
        const links = pickLinks(candidates, found).flatMap((link): ILink[] => {
          const range = toRange(cells, link.start, link.end)
          if (!range) return []
          const activate = () => this.#links.open(link.path, link.line, link.column)
          return [{ range, text: text.slice(link.start, link.end), activate }]
        })
        callback(links.length > 0 ? links : undefined)
      })
      .catch(() => callback(undefined))
  }
}
