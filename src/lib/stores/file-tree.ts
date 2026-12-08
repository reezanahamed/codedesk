import type { DirListing, EntryKind } from '../ipc/fs'
import type { GitMark, GitStatus } from '../ipc/git'
import type { TreeItem } from '../ui/TreeView.svelte'
import { childPath } from '../utils/paths'

/**
 * Turns folder listings + git status into the visible rows of the file panel
 * (style C, ui-spec §5.3). Pure functions: the store calls them in `$derived`.
 */

/** One visible row. `key` is the path relative to the opened folder. */
export interface FileRow extends TreeItem {
  name: string
  kind: EntryKind
  mark: GitMark | null
  /** Ignored by `.gitignore` (dimmed). */
  ignored: boolean
  /** Only known from git: deleted on disk (shown with `D`, can't be opened). */
  deleted: boolean
  /** The "… more not shown" line under a cut-off folder (not a real entry). */
  note: boolean
}

/** Git status prepared for fast lookups while building rows. */
export interface GitIndex {
  marks: ReadonlyMap<string, GitMark>
  ignored: ReadonlySet<string>
  /** Deleted paths per folder: folder → child name → is a folder. */
  deleted: ReadonlyMap<string, ReadonlyMap<string, boolean>>
}

const EMPTY_INDEX: GitIndex = { marks: new Map(), ignored: new Set(), deleted: new Map() }

/** Text of the line shown under a folder with too many entries. */
export const MORE_ENTRIES_LABEL = '… more entries not shown'

export function indexGit(status: GitStatus | null): GitIndex {
  if (!status?.repo) return EMPTY_INDEX
  const marks = new Map(Object.entries(status.marks))
  const deleted = new Map<string, Map<string, boolean>>()
  for (const [path, mark] of marks) {
    if (mark !== 'D' || path.endsWith('/')) continue
    // a/b/c.ts → '' has dir a, 'a' has dir b, 'a/b' has file c.ts
    const parts = path.split('/')
    let dir = ''
    parts.forEach((part, i) => {
      const children = deleted.get(dir) ?? new Map<string, boolean>()
      deleted.set(dir, children)
      const isDir = i < parts.length - 1
      children.set(part, (children.get(part) ?? false) || isDir)
      dir = childPath(dir, part)
    })
  }
  return { marks, ignored: new Set(status.ignored), deleted }
}

/** What a folder passes down to everything inside it. */
interface Inherited {
  untracked: boolean
  ignored: boolean
  deleted: boolean
}

/** Key of the opened folder itself (it can be untracked or ignored as a whole). */
const ROOT_KEY = ''

/**
 * Visible rows: the root's entries, and the entries of every expanded folder
 * under its row. Folders that are expanded but not loaded yet show no children.
 */
export function buildRows(
  listings: ReadonlyMap<string, DirListing>,
  expanded: ReadonlySet<string>,
  git: GitIndex,
): FileRow[] {
  const rows: FileRow[] = []
  const top: Inherited = {
    untracked: git.marks.get(ROOT_KEY) === 'U',
    ignored: git.ignored.has(ROOT_KEY),
    deleted: false,
  }
  addChildren(rows, ROOT_KEY, 0, top, listings, expanded, git)
  return rows
}

function addChildren(
  rows: FileRow[],
  dir: string,
  depth: number,
  inherited: Inherited,
  listings: ReadonlyMap<string, DirListing>,
  expanded: ReadonlySet<string>,
  git: GitIndex,
): void {
  const listing = inherited.deleted ? undefined : listings.get(dir)
  const entries = withDeleted(listing, git.deleted.get(dir))
  for (const entry of entries) {
    const key = childPath(dir, entry.name)
    const isDir = entry.kind === 'dir'
    const dirKey = `${key}/`
    const deleted = inherited.deleted || entry.deleted
    const ignored = inherited.ignored || git.ignored.has(key) || (isDir && git.ignored.has(dirKey))
    const untracked = inherited.untracked || (isDir && git.marks.get(dirKey) === 'U')
    const mark = markFor(git, key, isDir, deleted, untracked)
    const open = isDir && expanded.has(key)
    rows.push({
      key,
      name: entry.name,
      label: entry.name,
      kind: entry.kind,
      depth,
      expandable: isDir,
      expanded: open,
      mark,
      ignored,
      deleted,
      note: false,
    })
    if (open) {
      addChildren(rows, key, depth + 1, { untracked, ignored, deleted }, listings, expanded, git)
    }
  }
  if (listing?.truncated) rows.push(noteRow(dir, depth))
}

/** Deleted wins, then the path's own mark, then "inside an untracked folder". */
function markFor(
  git: GitIndex,
  key: string,
  isDir: boolean,
  deleted: boolean,
  untracked: boolean,
): GitMark | null {
  if (deleted) return 'D'
  const own = git.marks.get(key) ?? (isDir ? git.marks.get(`${key}/`) : undefined)
  if (own) return own
  return untracked ? 'U' : null
}

interface ShownEntry {
  name: string
  kind: EntryKind
  deleted: boolean
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** Listing entries plus deleted ones git knows about, each in its sorted place. */
function withDeleted(
  listing: DirListing | undefined,
  deleted: ReadonlyMap<string, boolean> | undefined,
): ShownEntry[] {
  const shown: ShownEntry[] = (listing?.entries ?? []).map((entry) => ({
    name: entry.name,
    kind: entry.kind,
    deleted: false,
  }))
  if (!deleted) return shown
  const present = new Set(shown.map((entry) => entry.name))
  for (const [name, isDir] of deleted) {
    if (present.has(name)) continue
    const ghost: ShownEntry = { name, kind: isDir ? 'dir' : 'file', deleted: true }
    shown.splice(insertIndex(shown, ghost), 0, ghost)
  }
  return shown
}

/** Where `entry` goes in a folders-first, natural-order list (binary search). */
function insertIndex(list: readonly ShownEntry[], entry: ShownEntry): number {
  const before = (a: ShownEntry, b: ShownEntry) => {
    const aDir = a.kind === 'dir'
    const bDir = b.kind === 'dir'
    if (aDir !== bDir) return aDir
    return collator.compare(a.name, b.name) < 0
  }
  let low = 0
  let high = list.length
  while (low < high) {
    const mid = (low + high) >> 1
    if (before(list[mid] as ShownEntry, entry)) low = mid + 1
    else high = mid
  }
  return low
}

function noteRow(dir: string, depth: number): FileRow {
  return {
    key: `${dir}\u0000more`,
    name: MORE_ENTRIES_LABEL,
    label: '',
    kind: 'other',
    depth,
    expandable: false,
    expanded: false,
    mark: null,
    ignored: false,
    deleted: false,
    note: true,
  }
}
