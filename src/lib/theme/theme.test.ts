import { describe, expect, it } from 'vitest'
import { ACCENT_PRESETS, applyAccent, cssVar, readToken, TOKEN_NAMES } from './theme'
import tokensCss from './tokens.css?raw'

/** Names declared in the first `:root { … }` block of tokens.css. */
function declaredTokenNames(css: string): string[] {
  const rootBlock = css.match(/:root\s*{([^}]*)}/)?.[1] ?? ''
  return [...rootBlock.matchAll(/--([a-z0-9-]+)\s*:/g)].map((m) => m[1] ?? '')
}

describe('theme tokens', () => {
  it('theme.ts lists exactly the tokens declared in tokens.css', () => {
    expect([...TOKEN_NAMES].sort()).toEqual(declaredTokenNames(tokensCss).sort())
  })

  it('has no duplicate names', () => {
    expect(new Set(TOKEN_NAMES).size).toBe(TOKEN_NAMES.length)
  })

  it('builds a CSS var reference', () => {
    expect(cssVar('bg-base')).toBe('var(--bg-base)')
  })

  it('reads a resolved token value from the document', () => {
    document.documentElement.style.setProperty('--bg-base', '#141413')
    expect(readToken('bg-base')).toBe('#141413')
  })
})

describe('applyAccent', () => {
  it('switches the accent, its hover and its selection color (12.24)', () => {
    const element = document.createElement('div')
    applyAccent('blue', element)
    expect(element.style.getPropertyValue('--accent')).toBe('var(--accent-blue)')
    expect(element.style.getPropertyValue('--accent-hover')).toBe('var(--accent-blue-hover)')
    expect(element.style.getPropertyValue('--accent-selection')).toBe(
      'var(--accent-blue-selection)',
    )
  })

  it('every accent has a selection color', () => {
    for (const preset of ACCENT_PRESETS) {
      expect(TOKEN_NAMES).toContain(`accent-${preset}-selection`)
    }
  })
})
