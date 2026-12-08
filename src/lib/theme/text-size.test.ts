import { describe, expect, it } from 'vitest'
import { applyTextSizes, readBaseTextSizes, scaleTextSizes, type TextSizes } from './text-size'

const DESIGN: TextSizes = {
  'terminal-font-size': 13,
  'terminal-line-height': 22,
  'file-row-font-size': 12.5,
  'file-row-height': 24,
  'viewer-font-size': 12.5,
  'viewer-line-height': 21,
}

describe('text sizes', () => {
  it('the default size gives the design values', () => {
    expect(scaleTextSizes(DESIGN, 13)).toEqual(DESIGN)
  })

  it('scales all together: half pixels for fonts, whole pixels for rows', () => {
    expect(scaleTextSizes(DESIGN, 16)).toEqual({
      'terminal-font-size': 16,
      'terminal-line-height': 27,
      'file-row-font-size': 15.5,
      'file-row-height': 30,
      'viewer-font-size': 15.5,
      'viewer-line-height': 26,
    })
  })

  it('without CSS (0 values) nothing is scaled and nothing is set', () => {
    const none = readBaseTextSizes(() => 0)
    expect(scaleTextSizes(none, 20)['file-row-height']).toBe(0)
    const element = document.createElement('div')
    applyTextSizes(none, element)
    expect(element.getAttribute('style')).toBeNull()
  })

  it('puts the values on the element as px', () => {
    const element = document.createElement('div')
    applyTextSizes(scaleTextSizes(DESIGN, 14), element)
    expect(element.style.getPropertyValue('--terminal-font-size')).toBe('14px')
    expect(element.style.getPropertyValue('--file-row-height')).toBe('26px')
  })
})

describe('applyAccent', () => {
  it('points --accent and --accent-hover at the preset', async () => {
    const { applyAccent } = await import('./theme')
    const element = document.createElement('div')
    applyAccent('blue', element)
    expect(element.style.getPropertyValue('--accent')).toBe('var(--accent-blue)')
    expect(element.style.getPropertyValue('--accent-hover')).toBe('var(--accent-blue-hover)')
  })
})

describe('playAlertSound', () => {
  it('does nothing (and does not throw) without Web Audio', async () => {
    const { playAlertSound } = await import('../utils/sound')
    expect(() => playAlertSound()).not.toThrow()
  })
})
