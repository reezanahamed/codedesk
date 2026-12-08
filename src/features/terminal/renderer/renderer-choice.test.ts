import { describe, expect, it } from 'vitest'
import {
  BACKEND_LABELS,
  preferredBackend,
  rendererOverride,
  shouldAnnounceBackend,
} from './renderer-choice'

describe('preferredBackend', () => {
  it('an override wins over the GPU setting', () => {
    expect(preferredBackend(rendererOverride('dom'), true)).toBe('dom')
    expect(preferredBackend(rendererOverride('webgl'), false)).toBe('webgl')
  })

  it('otherwise follows the GPU setting (unknown overrides are ignored)', () => {
    expect(preferredBackend(rendererOverride(undefined), true)).toBe('webgl')
    expect(preferredBackend(rendererOverride('canvas'), false)).toBe('dom')
  })

  it('has a plain label for each method', () => {
    expect(BACKEND_LABELS.webgl).toContain('WebGL')
    expect(BACKEND_LABELS.dom).toContain('DOM')
  })
})

describe('shouldAnnounceBackend', () => {
  it('announces only changes (many tabs report the same backend)', () => {
    expect(shouldAnnounceBackend('webgl')).toBe(true)
    expect(shouldAnnounceBackend('webgl')).toBe(false)
    expect(shouldAnnounceBackend('dom')).toBe(true)
    expect(shouldAnnounceBackend('webgl')).toBe(true)
  })
})
