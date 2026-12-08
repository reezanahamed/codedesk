/** Which rows a fixed-row-height virtual list draws. */
export interface VirtualRange {
  /** First drawn row (inclusive). */
  start: number
  /** Last drawn row (exclusive). */
  end: number
}

/**
 * Rows visible in a viewport of `height` px scrolled to `scrollTop`, plus
 * `overscan` rows above and below (no blank flashes while scrolling fast).
 */
export function visibleRange(
  count: number,
  rowHeight: number,
  scrollTop: number,
  height: number,
  overscan: number,
): VirtualRange {
  if (count === 0 || rowHeight <= 0) return { start: 0, end: 0 }
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight)
  const last = Math.ceil((Math.max(0, scrollTop) + Math.max(0, height)) / rowHeight)
  return {
    start: Math.max(0, Math.min(count, first - overscan)),
    end: Math.min(count, last + overscan),
  }
}

/**
 * New scrollTop that brings row `index` fully into view (unchanged if it is
 * already visible).
 */
export function scrollTopFor(
  index: number,
  rowHeight: number,
  scrollTop: number,
  height: number,
): number {
  const top = index * rowHeight
  const bottom = top + rowHeight
  if (top < scrollTop) return top
  if (bottom > scrollTop + height) return Math.max(0, bottom - height)
  return scrollTop
}
