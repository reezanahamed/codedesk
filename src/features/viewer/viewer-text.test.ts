import { describe, expect, it } from 'vitest'
import { languageOf } from './code-language'
import { normalizeLineEnds, textChange } from './text-change'
import { findMatches, matchFrom } from './text-search'

describe('textChange', () => {
  const pairs: [string, string][] = [
    ['a\nb\nc', 'a\nX\nc'],
    ['abc', 'abcabc'],
    ['aaaa', 'aa'],
    ['', 'new'],
    ['old', ''],
    ['one two', 'one 2 two'],
  ]
  for (const [before, after] of pairs) {
    it(`${JSON.stringify(before)} → ${JSON.stringify(after)}`, () => {
      const change = textChange(before, after)!
      expect(before.slice(0, change.from) + change.insert + before.slice(change.to)).toBe(after)
    })
  }

  it('touches only the changed part', () => {
    expect(textChange('a\nb\nc', 'a\nX\nc')).toEqual({ from: 2, to: 3, insert: 'X' })
    expect(textChange('same', 'same')).toBeNull()
  })

  it('normalizes Windows line ends', () => {
    expect(normalizeLineEnds('a\r\nb\rc\n')).toBe('a\nb\nc\n')
  })
})

describe('find in file', () => {
  it('ignores case, treats the term as plain text and stops at the limit', () => {
    expect(findMatches('Foo foo f.o', 'foo', 10)).toEqual([
      { from: 0, to: 3 },
      { from: 4, to: 7 },
    ])
    expect(findMatches('f.o foo', 'f.o', 10)).toHaveLength(1)
    expect(findMatches('aaaaaa', 'a', 3)).toHaveLength(4)
    expect(findMatches('abc', '', 10)).toEqual([])
  })

  it('starts at the next match and wraps', () => {
    const matches = findMatches('x..x..x', 'x', 10)
    expect(matchFrom(matches, 1)).toBe(1)
    expect(matchFrom(matches, 7)).toBe(0)
  })
})

describe('languageOf', () => {
  it('knows languages by file name', () => {
    const names = ['src/a.ts', 'a/Main.svelte', 'Cargo.lock', '.bashrc', '.env.local', 'Dockerfile']
    expect(names.map((name) => languageOf(name)?.name)).toEqual([
      'TypeScript',
      'HTML',
      'TOML',
      'Shell',
      'Shell',
      'Dockerfile',
    ])
    expect(languageOf('notes.unknownext')).toBeNull()
  })
})
