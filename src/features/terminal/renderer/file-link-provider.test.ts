import type { ILink } from '@xterm/xterm'
import { Terminal } from '@xterm/xterm'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { FileLinkProvider } from './file-link-provider'

// The real xterm buffer (it works without a screen), so wrapping and wide
// characters are the real thing.
describe('FileLinkProvider', () => {
  let terminal: Terminal
  const open = vi.fn()

  afterEach(() => terminal.dispose())

  async function linksAt(output: string, cols: number, row: number): Promise<ILink[] | undefined> {
    terminal = new Terminal({ cols, rows: 10, allowProposedApi: true })
    await new Promise<void>((resolve) => terminal.write(output, resolve))
    const provider = new FileLinkProvider(terminal, {
      find: async (paths) => paths.map((path) => (path === 'src/main.ts' ? path : null)),
      open,
    })
    return new Promise((resolve) => provider.provideLinks(row, resolve))
  }

  it('gives the cell range and opens at the line', async () => {
    const links = await linksAt('at src/main.ts:12:5 x', 80, 1)
    expect(links).toHaveLength(1)
    expect(links?.[0]?.range).toEqual({ start: { x: 4, y: 1 }, end: { x: 19, y: 1 } })
    links?.[0]?.activate(new MouseEvent('click'), '')
    expect(open).toHaveBeenCalledWith('src/main.ts', 12, 5)
  })

  it('joins wrapped rows, whichever row the mouse is on', async () => {
    const range = { start: { x: 4, y: 1 }, end: { x: 4, y: 2 } }
    expect((await linksAt('at src/main.ts', 10, 1))?.[0]?.range).toEqual(range)
    terminal.dispose()
    expect((await linksAt('at src/main.ts', 10, 2))?.[0]?.range).toEqual(range)
  })

  it('counts wide characters as two cells', async () => {
    const links = await linksAt('漢字 src/main.ts', 80, 1)
    expect(links?.[0]?.range).toEqual({ start: { x: 6, y: 1 }, end: { x: 16, y: 1 } })
  })

  it('answers undefined when nothing exists', async () => {
    expect(await linksAt('nope/a.ts', 80, 1)).toBeUndefined()
    terminal.dispose()
    expect(await linksAt('plain words', 80, 1)).toBeUndefined()
  })
})
