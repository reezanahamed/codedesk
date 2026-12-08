<script lang="ts" module>
  import type { TreeNavItem } from './tree-nav'

  /** A visible row of a `TreeView`. */
  export interface TreeItem extends TreeNavItem {
    /** Unique, stable key (e.g. the relative path). */
    key: string
  }
</script>

<script lang="ts" generics="T extends TreeItem">
  import type { Snippet } from 'svelte'
  import { TREE_TYPEAHEAD_RESET_MS } from '../constants'
  import { findByPrefix, treeKeyAction } from './tree-nav'
  import VirtualList from './VirtualList.svelte'

  /**
   * Generic virtualized tree (ui-spec §5.14): indent guides, chevrons, selection,
   * keyboard (↑↓ →/← Home/End PageUp/PageDown Enter, type-to-find, context-menu
   * key). The caller flattens its data into visible rows and draws each row's
   * content with the `row` snippet.
   */
  interface Props {
    items: readonly T[]
    selectedKey: string | null
    /** Accessible name. */
    label: string
    /** Height of every row in px. */
    rowHeight: number
    /** Content after the chevron (name, marks…). */
    content: Snippet<[T]>
    onselect: (item: T) => void
    ontoggle: (item: T) => void
    /** Enter / click on a row that can't expand. */
    onactivate: (item: T) => void
    /** Right-click or the context-menu key; x/y are viewport coordinates. */
    oncontextmenu?: (item: T, x: number, y: number) => void
    scrollTop?: number
  }

  let {
    items,
    selectedKey,
    label,
    rowHeight,
    content,
    onselect,
    ontoggle,
    onactivate,
    oncontextmenu,
    scrollTop = $bindable(0),
  }: Props = $props()

  const uid = $props.id()
  let list = $state<ReturnType<typeof VirtualList<T>>>()
  let focused = $state(false)
  let typed = ''
  let typedAt = 0

  const selectedIndex = $derived(items.findIndex((item) => item.key === selectedKey))

  /** `[0, 1, …, depth-1]`, cached: one indent guide per level. */
  const steps: number[][] = []
  function depthSteps(depth: number): number[] {
    return (steps[depth] ??= Array.from({ length: depth }, (_, i) => i))
  }

  function rowId(index: number): string {
    return `${uid}-row-${index}`
  }

  function select(index: number) {
    const item = items[index]
    if (!item) return
    onselect(item)
    list?.scrollToIndex(index)
  }

  function click(item: T) {
    onselect(item)
    if (item.expandable) ontoggle(item)
    else onactivate(item)
  }

  function openMenu(item: T, element: HTMLElement, index: number) {
    const box = element.getBoundingClientRect()
    oncontextmenu?.(item, box.left + rowHeight, box.top + (index + 1) * rowHeight - scrollTop)
  }

  /** Move keyboard focus to the tree (e.g. after a context menu closes). */
  export function focus(): void {
    list?.focus()
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return
    const viewport = event.currentTarget as HTMLElement
    const current = items[selectedIndex]
    if (current && (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) {
      event.preventDefault()
      openMenu(current, viewport, selectedIndex)
      return
    }
    const action = treeKeyAction(items, selectedIndex, event.key, list?.pageSize() ?? 1)
    if (action) {
      event.preventDefault()
      const item = items[action.index]
      if (!item) return
      if (action.type === 'select') select(action.index)
      else if (action.type === 'toggle') ontoggle(item)
      else if (item.expandable) ontoggle(item)
      else onactivate(item)
      return
    }
    if (event.key.length === 1 && event.key !== ' ') typeToFind(event)
  }

  function typeToFind(event: KeyboardEvent) {
    const now = event.timeStamp
    typed = now - typedAt > TREE_TYPEAHEAD_RESET_MS ? event.key : typed + event.key
    typedAt = now
    const found = findByPrefix(items, Math.max(0, selectedIndex), typed)
    if (found >= 0) {
      event.preventDefault()
      select(found)
    }
  }
</script>

<!-- Focus stays on the tree element (aria-activedescendant pattern), so rows never take it. -->
<div
  class="tree"
  class:focused
  onfocusin={() => (focused = true)}
  onfocusout={() => (focused = false)}
>
  <VirtualList
    bind:this={list}
    bind:scrollTop
    {items}
    {rowHeight}
    key={(item: T) => item.key}
    role="tree"
    aria-label={label}
    aria-activedescendant={selectedIndex >= 0 ? rowId(selectedIndex) : undefined}
    tabindex="0"
    {onkeydown}
  >
    {#snippet row(item: T, index: number)}
      <div
        id={rowId(index)}
        class="row"
        class:selected={item.key === selectedKey}
        role="treeitem"
        tabindex="-1"
        aria-selected={item.key === selectedKey}
        aria-expanded={item.expandable ? item.expanded : undefined}
        aria-level={item.depth + 1}
        onmousedown={(event) => {
          event.preventDefault()
          list?.focus()
        }}
        onclick={() => click(item)}
        onkeydown={() => {}}
        oncontextmenu={(event) => {
          if (!oncontextmenu) return
          event.preventDefault()
          onselect(item)
          oncontextmenu(item, event.clientX, event.clientY)
        }}
      >
        {#each depthSteps(item.depth) as step (step)}<span class="guide"></span>{/each}
        <span class="chevron" aria-hidden="true">
          {item.expandable ? (item.expanded ? '▾' : '▸') : ''}
        </span>
        {@render content(item)}
      </div>
    {/snippet}
  </VirtualList>
</div>

<style>
  .tree {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tree :global([role='tree']:focus) {
    outline: none;
  }
  .row {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 var(--space-12) 0 var(--space-8);
    font-family: var(--font-mono);
    font-size: var(--file-row-font-size);
    cursor: pointer;
    user-select: none;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .selected,
  .selected:hover {
    background: var(--bg-selected);
  }
  /* Keyboard focus is on the tree itself; show it on the selected row (ui-spec §7). */
  .focused .selected {
    outline: var(--border-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--border-width));
  }

  /* One indent step per depth: 15px wide incl. a 1px guide line (ui-spec §5.3). */
  .guide {
    flex-shrink: 0;
    width: calc(var(--space-14) + var(--border-width));
    height: 100%;
    margin-left: var(--space-6);
    border-left: var(--border-width) solid var(--guide);
  }
  .chevron {
    flex-shrink: 0;
    width: var(--space-16);
    color: var(--text-dim);
    font-size: var(--font-size-2xs);
    text-align: center;
  }
</style>
