import { describe, expect, it } from 'vitest'
import type { DirListing, FsEntry } from '../ipc/fs'
import type { GitStatus } from '../ipc/git'
import { buildRows, indexGit, MORE_ENTRIES_LABEL } from './file-tree'

const dir = (name: string): FsEntry => ({ name, kind: 'dir' })
const file = (name: string): FsEntry => ({ name, kind: 'file' })
const listing = (...entries: FsEntry[]): DirListing => ({ entries })

function git(marks: GitStatus['marks'], ignored: string[] = []): GitStatus {
  return { repo: true, branch: 'main', marks, ignored, truncated: false }
}

const LISTINGS = new Map<string, DirListing>([
  ['', listing(dir('node_modules'), dir('scratch'), dir('src'), file('a.ts'), file('debug.log'))],
  ['src', listing(dir('auth'), file('main.ts'))],
  ['src/auth', listing(file('auth.ts'))],
  ['scratch', listing(file('x.txt'))],
  ['node_modules', listing(dir('pkg'))],
])

const summary = (rows: ReturnType<typeof buildRows>) =>
  rows.map(
    (r) => `${'  '.repeat(r.depth)}${r.name}${r.mark ? ` ${r.mark}` : ''}${r.ignored ? ' ~' : ''}`,
  )

describe('buildRows', () => {
  it('shows only expanded folders, children under their parent', () => {
    const rows = buildRows(LISTINGS, new Set(['src']), indexGit(null))
    expect(rows.map((r) => r.key)).toEqual([
      'node_modules',
      'scratch',
      'src',
      'src/auth',
      'src/main.ts',
      'a.ts',
      'debug.log',
    ])
    expect(rows.find((r) => r.key === 'src')).toMatchObject({ expandable: true, expanded: true })
    expect(rows.find((r) => r.key === 'src/auth')).toMatchObject({ depth: 1, expanded: false })
  })

  it('an expanded folder that is not loaded yet shows no children', () => {
    const rows = buildRows(new Map([['', listing(dir('lib'))]]), new Set(['lib']), indexGit(null))
    expect(rows).toHaveLength(1)
  })

  it('marks files, untracked folders (inherited) and ignored entries (inherited)', () => {
    const status = git({ 'src/auth/auth.ts': 'M', 'a.ts': 'A', 'scratch/': 'U' }, [
      'node_modules/',
      'debug.log',
    ])
    const rows = buildRows(
      LISTINGS,
      new Set(['src', 'src/auth', 'scratch', 'node_modules']),
      indexGit(status),
    )
    expect(summary(rows)).toEqual([
      'node_modules ~',
      '  pkg ~',
      'scratch U',
      '  x.txt U',
      'src',
      '  auth',
      '    auth.ts M',
      '  main.ts',
      'a.ts A',
      'debug.log ~',
    ])
  })

  it('an untracked or ignored opened folder marks everything in it', () => {
    const untracked = buildRows(LISTINGS, new Set(), indexGit(git({ '': 'U' })))
    expect(untracked.every((r) => r.mark === 'U')).toBe(true)
    const ignored = buildRows(LISTINGS, new Set(), indexGit(git({}, [''])))
    expect(ignored.every((r) => r.ignored && r.mark === null)).toBe(true)
  })

  it('adds deleted files (and their gone folders) in sorted place with D', () => {
    const status = git({ 'src/old.ts': 'D', 'gone/deep/x.ts': 'D', 'b-gone.ts': 'D' })
    const rows = buildRows(LISTINGS, new Set(['src', 'gone', 'gone/deep']), indexGit(status))
    expect(summary(rows)).toEqual([
      'gone D',
      '  deep D',
      '    x.ts D',
      'node_modules',
      'scratch',
      'src',
      '  auth',
      '  main.ts',
      '  old.ts D',
      'a.ts',
      'b-gone.ts D',
      'debug.log',
    ])
    expect(rows.find((r) => r.key === 'gone/deep/x.ts')?.deleted).toBe(true)
    expect(rows.find((r) => r.key === 'src/main.ts')?.deleted).toBe(false)
  })

  it('outside a repo there are no marks', () => {
    const status: GitStatus = {
      repo: false,
      branch: null,
      marks: {},
      ignored: [],
      truncated: false,
    }
    const rows = buildRows(LISTINGS, new Set(), indexGit(status))
    expect(rows.every((r) => r.mark === null && !r.ignored)).toBe(true)
  })

  it('a cut-off folder ends with a note row', () => {
    const listings = new Map([['', { entries: [file('a')], truncated: true }]])
    const rows = buildRows(listings, new Set(), indexGit(null))
    expect(rows.at(-1)).toMatchObject({ name: MORE_ENTRIES_LABEL, note: true, expandable: false })
  })

  it('builds 10k rows fast (first paint budget 150 ms)', () => {
    const big = new Map([
      ['', listing(...Array.from({ length: 10_000 }, (_, i) => file(`file${i}.txt`)))],
    ])
    const start = performance.now()
    const rows = buildRows(big, new Set(), indexGit(git({ 'file5.txt': 'M' })))
    expect(rows).toHaveLength(10_000)
    expect(performance.now() - start).toBeLessThan(50)
  })
})
