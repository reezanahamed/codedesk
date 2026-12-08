/** One replaced range: `from`–`to` in the old text becomes `insert`. */
export interface TextChange {
  from: number
  to: number
  insert: string
}

/**
 * The smallest single replacement that turns `before` into `after`, or null if
 * they are equal. Live reload applies only this, so the scroll position, the
 * selection and the syntax colors of the rest stay as they are.
 */
export function textChange(before: string, after: string): TextChange | null {
  if (before === after) return null
  const shorter = Math.min(before.length, after.length)
  let start = 0
  while (start < shorter && before.charCodeAt(start) === after.charCodeAt(start)) start++
  let end = 0
  while (
    end < shorter - start &&
    before.charCodeAt(before.length - 1 - end) === after.charCodeAt(after.length - 1 - end)
  ) {
    end++
  }
  return {
    from: start,
    to: before.length - end,
    insert: after.slice(start, after.length - end),
  }
}

/** All line ends as `\n` (how the editor counts positions). */
export function normalizeLineEnds(text: string): string {
  return text.includes('\r') ? text.replace(/\r\n?/g, '\n') : text
}
