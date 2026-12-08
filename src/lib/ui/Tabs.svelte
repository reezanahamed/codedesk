<script lang="ts">
  import type { Snippet } from 'svelte'
  import { TAB_DRAG_THRESHOLD_PX } from '../constants'
  import Icon from '../icons/Icon.svelte'
  import StatusDot from './StatusDot.svelte'
  import { dropIndex } from './tab-drag'
  import TabRenameInput from './TabRenameInput.svelte'
  import type { TabItem } from './types'

  interface Props {
    items: TabItem[]
    activeId: string | null
    /** Accessible name of the tab list. */
    label: string
    onselect: (id: string) => void
    onclose?: (id: string) => void
    /** Double-click renames; gives the new text (may be empty). */
    onrename?: (id: string, name: string) => void
    /** Drag to reorder; gives the tab's new index. */
    onreorder?: (id: string, toIndex: number) => void
    /** Content after the tabs, outside the scrolling list so it stays visible (e.g. the + button). */
    after?: Snippet
  }

  let { items, activeId, label, onselect, onclose, onrename, onreorder, after }: Props = $props()

  const MAIN_BUTTON = 0
  const MIDDLE_BUTTON = 1
  let list = $state<HTMLElement>()
  let editingId = $state<string | null>(null)
  /** Pointer pressed on a tab; `moving` once it passed the drag threshold. */
  let drag = $state<{ id: string; startX: number; moving: boolean } | null>(null)

  function tabElements(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])]
  }

  function tooltip(item: TabItem): string {
    const first = item.dotLabel ? `${item.label} — ${item.dotLabel}` : item.label
    return item.details ? `${first}\n${item.details}` : first
  }

  const isFixed = (id: string) => items.find((item) => item.id === id)?.fixed === true

  function startRename(id: string) {
    if (onrename && !isFixed(id)) editingId = id
  }

  function finishRename(id: string, name?: string) {
    editingId = null
    if (name !== undefined) onrename?.(id, name)
    tabElements()[items.findIndex((item) => item.id === id)]?.focus()
  }

  function onpointerdown(event: PointerEvent, id: string) {
    if (event.button !== MAIN_BUTTON || !onreorder || editingId || isFixed(id)) return
    if ((event.target as HTMLElement).closest('button, input')) return
    drag = { id, startX: event.clientX, moving: false }
  }

  function onWindowPointerMove(event: PointerEvent) {
    if (!drag || !onreorder) return
    if (!drag.moving && Math.abs(event.clientX - drag.startX) < TAB_DRAG_THRESHOLD_PX) return
    drag.moving = true
    const from = items.findIndex((item) => item.id === drag?.id)
    const centers = tabElements().map((tab) => {
      const rect = tab.getBoundingClientRect()
      return rect.left + rect.width / 2
    })
    const to = dropIndex(event.clientX, centers, from)
    if (from >= 0 && to !== from) onreorder(drag.id, to)
  }

  function focusTab(index: number) {
    const item = items[index]
    if (!item) return
    onselect(item.id)
    tabElements()[index]?.focus()
  }

  function onkeydown(event: KeyboardEvent, index: number) {
    const last = items.length - 1
    const target: Record<string, number> = {
      ArrowRight: index === last ? 0 : index + 1,
      ArrowLeft: index === 0 ? last : index - 1,
      Home: 0,
      End: last,
    }
    const next = target[event.key]
    if (next === undefined) return
    event.preventDefault()
    focusTab(next)
  }

  // Keep the active tab visible when there are more tabs than space.
  $effect(() => {
    const index = items.findIndex((item) => item.id === activeId)
    const tab = tabElements()[index]
    tab?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
  })

  /** A normal mouse wheel only scrolls up/down; turn that into sideways scrolling. */
  function onwheel(event: WheelEvent) {
    if (!list || event.deltaX !== 0) return
    list.scrollLeft += event.deltaY
  }

  function onauxclick(event: MouseEvent, id: string) {
    if (event.button === MIDDLE_BUTTON && onclose) {
      event.preventDefault()
      onclose(id)
    }
  }
</script>

<svelte:window onpointermove={onWindowPointerMove} onpointerup={() => (drag = null)} />

<div class="row">
  <div class="tabs" role="tablist" aria-label={label} bind:this={list} {onwheel}>
    {#each items as item, index (item.id)}
      {@const active = item.id === activeId}
      <div
        class="tab"
        class:active
        class:dragging={drag?.moving && drag.id === item.id}
        role="tab"
        aria-selected={active}
        tabindex={active ? 0 : -1}
        title={tooltip(item)}
        onclick={() => onselect(item.id)}
        ondblclick={() => startRename(item.id)}
        onkeydown={(event) => onkeydown(event, index)}
        onauxclick={(event) => onauxclick(event, item.id)}
        onpointerdown={(event) => onpointerdown(event, item.id)}
      >
        {#if item.dot}<StatusDot tone={item.dot} label={item.dotLabel} />{/if}
        {#if editingId === item.id}
          <TabRenameInput
            value={item.label}
            label="Rename tab {item.label}"
            oncommit={(name) => finishRename(item.id, name)}
            oncancel={() => finishRename(item.id)}
          />
        {:else}
          <span class="label">{item.label}</span>
        {/if}
        {#if onclose}
          <button
            type="button"
            class="close"
            tabindex="-1"
            aria-label="Close tab {item.label}"
            onclick={(event) => {
              event.stopPropagation()
              onclose(item.id)
            }}
          >
            <Icon name="close" size="var(--icon-xs)" />
          </button>
        {/if}
      </div>
    {/each}
  </div>
  {@render after?.()}
</div>

<style>
  /* The row may shrink; the tab list scrolls sideways inside it (no scrollbar,
     wheel / keyboard / active-tab scrolling instead), and never overlaps
     whatever comes after the row. */
  .row {
    display: flex;
    align-items: stretch;
    min-width: 0;
    height: 100%;
  }

  .tabs {
    display: flex;
    align-items: stretch;
    gap: var(--space-2);
    min-width: 0;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }

  .tab {
    position: relative;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-8);
    padding: 0 var(--space-14);
    background: transparent;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--tab-font-size);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--dur-fast),
      color var(--dur-fast);
  }

  .tab:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .dragging {
    opacity: var(--drag-opacity);
    cursor: grabbing;
  }

  .active,
  .active:hover {
    background: var(--bg-base);
    color: var(--text);
    box-shadow: inset 0 calc(-1 * var(--focus-ring-width)) 0 var(--accent);
  }

  /* Close button shows on hover / focus and sits over the right padding,
     so the tab never changes width. */
  .close {
    position: absolute;
    right: var(--space-2);
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--control-xs);
    height: var(--control-xs);
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--text-muted);
    cursor: pointer;
    visibility: hidden;
  }
  .active .close {
    background: var(--bg-base);
  }
  .tab:hover .close,
  .tab:focus-visible .close {
    visibility: visible;
  }
  .close:hover {
    color: var(--text);
  }
</style>
