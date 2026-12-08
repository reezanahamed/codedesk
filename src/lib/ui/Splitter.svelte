<script lang="ts">
  import { dragResize, keyResize, type SplitterSide } from './splitter'

  interface Props {
    /** Current width of the panel this splitter resizes. */
    value: number
    min: number
    max: number
    side: SplitterSide
    /** Accessible name, e.g. "Resize sidebar". */
    label: string
    onresize: (width: number) => void
    /** Double-click: back to the default width. */
    onreset?: () => void
  }

  let { value, min, max, side, label, onresize, onreset }: Props = $props()

  let drag = $state<{ pointerId: number; startX: number; startValue: number } | null>(null)

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0) return
    event.preventDefault()
    ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
    drag = { pointerId: event.pointerId, startX: event.clientX, startValue: value }
  }

  function onpointermove(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return
    onresize(dragResize(drag.startValue, event.clientX - drag.startX, { min, max, side }))
  }

  function endDrag(event: PointerEvent) {
    if (drag?.pointerId === event.pointerId) drag = null
  }

  function onkeydown(event: KeyboardEvent) {
    const next = keyResize(event.key, event.shiftKey, { value, min, max, side })
    if (next === null) return
    event.preventDefault()
    onresize(next)
  }
</script>

<!-- A focusable separator is an interactive widget in WAI-ARIA (window splitter
     pattern); Svelte's a11y check treats every separator as static. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter"
  class:dragging={drag !== null}
  role="separator"
  aria-orientation="vertical"
  aria-label={label}
  aria-valuenow={Math.round(value)}
  aria-valuemin={min}
  aria-valuemax={Math.round(max)}
  tabindex="0"
  {onpointerdown}
  {onpointermove}
  onpointerup={endDrag}
  onpointercancel={endDrag}
  {onkeydown}
  ondblclick={onreset}
></div>

<style>
  /* A 1px divider line with a wider invisible hit area on both sides. */
  .splitter {
    position: relative;
    z-index: var(--z-splitter);
    flex-shrink: 0;
    width: var(--border-width);
    background: var(--border);
    cursor: col-resize;
    touch-action: none;
    transition: background var(--dur-fast);
  }

  .splitter::before {
    content: '';
    position: absolute;
    inset: 0 calc(var(--splitter-hit-width) / -2);
  }

  .splitter:hover,
  .splitter.dragging,
  .splitter:focus-visible {
    background: var(--accent);
  }

  .splitter:focus-visible {
    outline: none;
  }
</style>
