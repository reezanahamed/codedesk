<script lang="ts" generics="T">
  import type { Snippet } from 'svelte'
  import { VIRTUAL_LIST_OVERSCAN, VIRTUAL_LIST_UNMEASURED_ROWS } from '../constants'
  import { scrollTopFor, visibleRange } from './virtual-range'

  /**
   * Fixed-row-height virtual list: draws only the rows in view (+ overscan), so
   * 10k+ rows scroll smoothly (engineering-standards §9). Rows are absolutely
   * placed inside one tall spacer.
   */
  interface Props {
    items: readonly T[]
    /** Height of every row in px. */
    rowHeight: number
    key: (item: T) => string
    row: Snippet<[T, number]>
    /** Scroll position; bind it to keep it per view (e.g. per folder). */
    scrollTop?: number
    /** Extra attributes for the scrolling element (role, aria-*, tabindex, handlers…). */
    [attribute: string]: unknown
  }

  let { items, rowHeight, key, row, scrollTop = $bindable(0), ...rest }: Props = $props()

  let viewport = $state<HTMLElement>()
  let height = $state(0)

  // Before the first measure (and in tests, where nothing has a size) draw a
  // screenful's worth instead of nothing.
  const shownHeight = $derived(height > 0 ? height : VIRTUAL_LIST_UNMEASURED_ROWS * rowHeight)
  const range = $derived(
    visibleRange(items.length, rowHeight, scrollTop, shownHeight, VIRTUAL_LIST_OVERSCAN),
  )
  const slice = $derived(items.slice(range.start, range.end))

  // Restore a saved position (switching folders) and clamp after the list shrinks.
  $effect(() => {
    if (viewport && Math.abs(viewport.scrollTop - scrollTop) > 1) viewport.scrollTop = scrollTop
  })

  /** Scroll just enough to show row `index`. */
  export function scrollToIndex(index: number): void {
    const next = scrollTopFor(index, rowHeight, scrollTop, shownHeight)
    if (next !== scrollTop) scrollTop = next
  }

  /** Move keyboard focus to the list itself. */
  export function focus(): void {
    viewport?.focus()
  }

  /** Number of rows that fit in the viewport (PageUp / PageDown). */
  export function pageSize(): number {
    return Math.max(1, Math.floor(shownHeight / rowHeight))
  }
</script>

<div
  class="viewport"
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => {
    if (viewport) scrollTop = viewport.scrollTop
  }}
  {...rest}
>
  <div class="spacer" style:height="{items.length * rowHeight}px">
    {#each slice as item, i (key(item))}
      <div class="slot" style:top="{(range.start + i) * rowHeight}px" style:height="{rowHeight}px">
        {@render row(item, range.start + i)}
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    contain: strict;
  }
  .spacer {
    position: relative;
    width: 100%;
  }
  .slot {
    position: absolute;
    left: 0;
    right: 0;
  }
</style>
