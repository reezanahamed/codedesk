/** Finds file paths in terminal text: compiler errors, grep, git, agents, `ls`… */

export interface PathCandidate {
  /** Clickable part of the text: `start` inclusive, `end` exclusive. */
  start: number
  end: number
  /** The path as printed, without the line part. */
  path: string
  /** 1-based, null if not given. */
  line: number | null
  column: number | null
}

/** `File "src/a.py", line 12` (Python). */
const PYTHON_FRAME = /File "([^"]+)", line (\d+)/g
/** Anything between spaces, quotes and other characters that paths hardly ever have. */
const TOKEN = /[^\s"'`<>|*?│┃]+/g
const URL_START = /^[a-z][a-z0-9+.-]*:\/\//i
const CLOSERS: Record<string, string> = { ')': '(', ']': '[', '}': '{' }
/** `path(12,5)`: TypeScript, MSBuild. */
const PAREN_POSITION = /^(.+?)\((\d+)(?:,(\d+))?\)/
/** `path:12:5`, `path:12`, `path:12:text` (grep), `path:text`. */
const COLON_POSITION = /^([^:]+)(?::(\d+)(?::(\d+))?)?/
/** `path#L12` (GitHub style). */
const HASH_POSITION = /^([^:#]+)#L(\d+)/
/** `src/a.ts` or `a.ts`; plain words are never paths. */
const LOOKS_LIKE_PATH = /\/|\.[A-Za-z0-9_]/

const toNumber = (text: string | undefined) => (text === undefined ? null : Number(text))

/** Cut sentence punctuation and closing brackets without a partner: `src/a.ts).` → `src/a.ts`. */
function trimEnd(text: string): string {
  let end = text.length
  while (end > 0) {
    const last = text.charAt(end - 1)
    const opener = CLOSERS[last]
    const unmatched =
      opener !== undefined &&
      text.slice(0, end).split(opener).length < text.slice(0, end).split(last).length
    if (!unmatched && !'.,;:!'.includes(last)) break
    end--
  }
  return text.slice(0, end)
}

/** Split `path` + position; null if it can't be a path. */
function parse(raw: string, start: number): PathCandidate | null {
  const text = trimEnd(raw)
  const match = PAREN_POSITION.exec(text) ?? HASH_POSITION.exec(text) ?? COLON_POSITION.exec(text)
  const path = match?.[1]
  if (!match || !path || !LOOKS_LIKE_PATH.test(path)) return null
  return {
    start,
    end: start + match[0].length,
    path,
    line: toNumber(match[2]),
    column: toNumber(match[3]),
  }
}

/** Possible readings of one token, most likely first. */
function readToken(token: string, start: number): PathCandidate[] {
  const found: (PathCandidate | null)[] = []
  const unopened = token.replace(/^[([{]+/, '')
  found.push(parse(token, start))
  if (unopened !== token) found.push(parse(unopened, start + token.length - unopened.length))
  // `Update(src/a.ts)` (Claude Code), `--config=src/a.ts`.
  for (const separator of ['(', '=']) {
    const cut = token.indexOf(separator) + 1
    if (cut > 1) found.push(parse(token.slice(cut), start + cut))
  }
  // `a/src/x.ts` and `b/src/x.ts` in a git diff.
  const first = found[0]
  if (first && /^[ab]\/./.test(first.path)) found.push({ ...first, path: first.path.slice(2) })
  return found.filter((candidate) => candidate !== null)
}

/**
 * Everything in `text` that may be a file path. Candidates can overlap (several
 * readings of the same text): the first one that really exists should win.
 */
export function findPathCandidates(text: string): PathCandidate[] {
  const candidates: PathCandidate[] = []
  for (const match of text.matchAll(PYTHON_FRAME)) {
    const [whole, path = '', line] = match
    const end = match.index + whole.length
    candidates.push({ start: match.index, end, path, line: toNumber(line), column: null })
  }
  for (const match of text.matchAll(TOKEN)) {
    if (!URL_START.test(match[0])) candidates.push(...readToken(match[0], match.index))
  }
  return candidates
}

/** Keep candidates that exist (`found[i]` = real path), without overlaps. */
export function pickLinks(candidates: PathCandidate[], found: (string | null)[]): PathCandidate[] {
  const links: PathCandidate[] = []
  candidates.forEach((candidate, index) => {
    const path = found[index]
    if (!path) return
    if (links.some((link) => candidate.start < link.end && link.start < candidate.end)) return
    links.push({ ...candidate, path })
  })
  return links
}
