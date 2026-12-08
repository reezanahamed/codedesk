/** Keyboard behaviour of `TreeView` as pure functions (WAI-ARIA tree pattern). */

/** What the tree needs to know about a row for keyboard navigation. */
export interface TreeNavItem {
  depth: number
  expandable: boolean
  expanded: boolean
  /** Text matched by type-to-find. */
  label: string
}

export type TreeAction =
  | { type: 'select'; index: number }
  | { type: 'toggle'; index: number }
  | { type: 'activate'; index: number }

/**
 * Action for a navigation key on the row at `index` (-1 = nothing selected).
 * ↑↓ move, →/← expand/collapse or go to child/parent, Home/End, PageUp/PageDown,
 * Enter activates. Returns null for other keys.
 */
export function treeKeyAction(
  items: readonly TreeNavItem[],
  index: number,
  key: string,
  pageSize: number,
): TreeAction | null {
  const last = items.length - 1
  if (last < 0) return null
  if (index < 0 || index > last) {
    return ['ArrowDown', 'ArrowUp', 'Home', 'End', 'PageDown', 'PageUp'].includes(key)
      ? { type: 'select', index: key === 'End' || key === 'ArrowUp' ? last : 0 }
      : null
  }
  const item = items[index] as TreeNavItem
  const clamp = (target: number) => Math.max(0, Math.min(last, target))
  switch (key) {
    case 'ArrowDown':
      return { type: 'select', index: clamp(index + 1) }
    case 'ArrowUp':
      return { type: 'select', index: clamp(index - 1) }
    case 'Home':
      return { type: 'select', index: 0 }
    case 'End':
      return { type: 'select', index: last }
    case 'PageDown':
      return { type: 'select', index: clamp(index + pageSize) }
    case 'PageUp':
      return { type: 'select', index: clamp(index - pageSize) }
    case 'ArrowRight':
      if (item.expandable && !item.expanded) return { type: 'toggle', index }
      if (item.expanded && (items[index + 1]?.depth ?? -1) > item.depth) {
        return { type: 'select', index: index + 1 }
      }
      return null
    case 'ArrowLeft': {
      if (item.expandable && item.expanded) return { type: 'toggle', index }
      const parent = parentIndex(items, index)
      return parent < 0 ? null : { type: 'select', index: parent }
    }
    case 'Enter':
      return { type: 'activate', index }
    default:
      return null
  }
}

/** Index of the row's parent (nearest row above with a smaller depth), -1 at top level. */
export function parentIndex(items: readonly TreeNavItem[], index: number): number {
  const depth = items[index]?.depth ?? 0
  for (let i = index - 1; i >= 0; i--) {
    if ((items[i]?.depth ?? 0) < depth) return i
  }
  return -1
}

/**
 * Type-to-find: the next row whose label starts with `prefix` (no case), searching
 * from `from` and wrapping around. A one-letter prefix starts after `from` (pressing
 * the same letter again cycles); a longer one may stay on `from`. -1 = no match.
 */
export function findByPrefix(items: readonly TreeNavItem[], from: number, prefix: string): number {
  const wanted = prefix.toLowerCase()
  const count = items.length
  const offset = wanted.length === 1 ? 1 : 0
  for (let step = 0; step < count; step++) {
    const index = (((from + offset + step) % count) + count) % count
    if (items[index]?.label.toLowerCase().startsWith(wanted)) return index
  }
  return -1
}
