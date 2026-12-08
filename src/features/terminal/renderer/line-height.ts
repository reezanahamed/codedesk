/**
 * xterm's `lineHeight` is a multiple of the font's own box height (ascent +
 * descent, about 1.3 × the font size for JetBrains Mono), not of the font size.
 * The design gives the row height in px, so the ratio needs the measured box.
 */

/** xterm rejects a line height below 1 (glyphs would be cut off). */
export const NATURAL_LINE_HEIGHT = 1

/**
 * Height of one row in device pixels, from xterm's screen element. xterm rounds
 * the height of the whole screen, so the division is rounded back.
 */
export function deviceRowHeight(screenHeightPx: number, rows: number, dpr: number): number {
  return Math.round((screenHeightPx / rows) * dpr)
}

/**
 * The `lineHeight` option that makes rows `targetPx` high. `naturalDevicePx` is
 * the row height in device pixels at line height 1.
 */
export function lineHeightRatio(targetPx: number, naturalDevicePx: number, dpr: number): number {
  // Hidden or not measured yet: the font's own height is always readable.
  if (!(naturalDevicePx > 0)) return NATURAL_LINE_HEIGHT
  const target = Math.round(targetPx * dpr)
  if (target <= naturalDevicePx) return NATURAL_LINE_HEIGHT
  // xterm floors `natural × ratio`: aim at the middle of the pixel, so a
  // floating point error cannot lose a whole one.
  return (target + 0.5) / naturalDevicePx
}
