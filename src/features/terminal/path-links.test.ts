import { describe, expect, it } from 'vitest'
import { findPathCandidates, pickLinks } from './path-links'

/** The links shown for `text` when exactly `existing` are real files. */
function links(text: string, existing: string[]) {
  const candidates = findPathCandidates(text)
  const found = candidates.map(({ path }) => {
    const tidy = path.replace(/^\.\//, '')
    return existing.includes(tidy) ? tidy : null
  })
  return pickLinks(candidates, found).map(({ start, end, path, line, column }) => ({
    text: text.slice(start, end),
    path,
    at: [line, column],
  }))
}

describe('file paths in terminal text', () => {
  const A = 'src/a.ts'
  const cases: [name: string, text: string, clickable: string, at: (number | null)[]][] = [
    ['plain', 'see src/a.ts for more', 'src/a.ts', [null, null]],
    ['line', 'src/a.ts:12', 'src/a.ts:12', [12, null]],
    ['line and column', '  at src/a.ts:12:5', 'src/a.ts:12:5', [12, 5]],
    ['dot slash', './src/a.ts:3', './src/a.ts:3', [3, null]],
    ['end of sentence', 'I changed src/a.ts.', 'src/a.ts', [null, null]],
    ['brackets', '(src/a.ts:12:5)', 'src/a.ts:12:5', [12, 5]],
    ['quotes', 'open "src/a.ts"', 'src/a.ts', [null, null]],
    ['backticks', 'in `src/a.ts:7`,', 'src/a.ts:7', [7, null]],
    ['eslint / tsc colon', 'src/a.ts:12:5: error', 'src/a.ts:12:5', [12, 5]],
    ['tsc parentheses', 'src/a.ts(12,5): error TS1', 'src/a.ts(12,5)', [12, 5]],
    ['grep -n', 'src/a.ts:12:const x = 1', 'src/a.ts:12', [12, null]],
    ['grep', 'src/a.ts:const x', 'src/a.ts', [null, null]],
    ['GitHub style', 'src/a.ts#L42', 'src/a.ts#L42', [42, null]],
    ['rustc arrow', '   --> src/a.ts:9:1', 'src/a.ts:9:1', [9, 1]],
    ['Python', 'File "src/a.ts", line 8, in f', 'File "src/a.ts", line 8', [8, null]],
    ['Claude Code', '● Update(src/a.ts)', 'src/a.ts', [null, null]],
    ['option', '--config=src/a.ts', 'src/a.ts', [null, null]],
    ['git diff', '+++ b/src/a.ts', 'b/src/a.ts', [null, null]],
  ]
  for (const [name, text, clickable, at] of cases) {
    it(`${name}: ${text}`, () => {
      expect(links(text, [A])).toEqual([{ text: clickable, path: A, at }])
    })
  }

  it('keeps brackets that belong to the path (Next.js routes)', () => {
    const route = 'app/(shop)/[id]/page.tsx'
    expect(links(`${route}:4`, [route])).toEqual([
      { text: `${route}:4`, path: route, at: [4, null] },
    ])
  })

  it('finds several paths in one line', () => {
    expect(links('mv src/a.ts b.ts', [A, 'b.ts']).map((l) => l.path)).toEqual([A, 'b.ts'])
  })

  it('a real a/ folder wins over the git diff prefix', () => {
    expect(links('a/x.ts', ['a/x.ts', 'x.ts'])[0]?.path).toBe('a/x.ts')
  })

  it('ignores web links and plain words', () => {
    expect(findPathCandidates('https://example.com/src/a.ts')).toEqual([])
    expect(findPathCandidates('all tests passed')).toEqual([])
  })

  it('shows nothing for paths that are not files', () => {
    expect(links('and/or 1/2 v1.2.3', [A])).toEqual([])
  })
})
