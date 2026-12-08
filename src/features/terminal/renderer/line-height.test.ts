import { describe, expect, it } from 'vitest'
import { deviceRowHeight, lineHeightRatio, NATURAL_LINE_HEIGHT } from './line-height'

const ROWS = 24

/** xterm's own formula (WebglRenderer / DomRenderer `_updateDimensions`). */
function xtermRow(fontBoxPx: number, lineHeight: number, dpr: number): number {
  return Math.floor(Math.ceil(fontBoxPx * dpr) * lineHeight)
}

function xtermScreenHeight(devicePx: number, dpr: number): number {
  return Math.round((devicePx * ROWS) / dpr)
}

describe('terminal line height', () => {
  it.each([1, 1.1, 1.25, 1.5, 1.75, 2, 3])('22px rows at %s× scaling', (dpr) => {
    // 13px JetBrains Mono: ascent 1.02 + descent 0.3; and two other fonts.
    for (const fontBoxPx of [17.16, 17, 15.4]) {
      const natural = deviceRowHeight(
        xtermScreenHeight(xtermRow(fontBoxPx, NATURAL_LINE_HEIGHT, dpr), dpr),
        ROWS,
        dpr,
      )
      expect(natural).toBe(Math.ceil(fontBoxPx * dpr))
      const ratio = lineHeightRatio(22, natural, dpr)
      expect(xtermRow(fontBoxPx, ratio, dpr)).toBe(Math.round(22 * dpr))
    }
  })

  it('never goes below 1, also when nothing could be measured', () => {
    expect(lineHeightRatio(22, 30, 1)).toBe(NATURAL_LINE_HEIGHT)
    expect(lineHeightRatio(22, 0, 1)).toBe(NATURAL_LINE_HEIGHT)
    expect(lineHeightRatio(22, NaN, 1)).toBe(NATURAL_LINE_HEIGHT)
  })
})
