export interface TextMatch {
  from: number
  to: number
}

/** Matches of `term` (plain text, upper/lower case ignored), at most `max + 1`. */
export function findMatches(text: string, term: string, max: number): TextMatch[] {
  if (!term) return []
  const pattern = new RegExp(term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi')
  const matches: TextMatch[] = []
  for (const match of text.matchAll(pattern)) {
    matches.push({ from: match.index, to: match.index + match[0].length })
    if (matches.length > max) break
  }
  return matches
}

/** Index of the first match at or after `position`, wrapping to the first one. */
export function matchFrom(matches: TextMatch[], position: number): number {
  const index = matches.findIndex((match) => match.from >= position)
  return index < 0 ? 0 : index
}
