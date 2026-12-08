<script lang="ts">
  import type { Snippet } from 'svelte'

  import type { TooltipAlign, TooltipPlacement } from './types'

  interface Props {
    text: string
    /** Optional shortcut shown after the text, e.g. "Ctrl+Shift+B". */
    shortcut?: string
    placement?: TooltipPlacement
    align?: TooltipAlign
    children: Snippet
  }

  let { text, shortcut, placement = 'bottom', align = 'center', children }: Props = $props()
</script>

<!-- Visual hint only: the trigger carries its own aria-label. Shows on hover and
     keyboard focus after a short delay (CSS only, no timers). -->
<span class="wrap">
  {@render children()}
  <span class="bubble {placement} align-{align}" aria-hidden="true">
    {text}{#if shortcut}<span class="shortcut">{shortcut}</span>{/if}
  </span>
</span>

<style>
  .wrap {
    position: relative;
    display: inline-flex;
  }

  .bubble {
    position: absolute;
    z-index: var(--z-tooltip);
    display: flex;
    gap: var(--space-8);
    max-width: var(--tooltip-max-width);
    padding: var(--space-4) var(--space-8);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg-menu);
    color: var(--text);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-normal);
    white-space: nowrap;
    pointer-events: none;
    visibility: hidden;
    opacity: 0;
    transition: opacity var(--dur-fast);
  }

  .wrap:hover > .bubble,
  .wrap:has(:focus-visible) > .bubble {
    visibility: visible;
    opacity: 1;
    transition-delay: var(--tooltip-delay);
  }

  .shortcut {
    color: var(--text-dim);
    font-family: var(--font-mono);
  }

  .bottom {
    top: calc(100% + var(--space-4));
  }
  .top {
    bottom: calc(100% + var(--space-4));
  }
  .right {
    left: calc(100% + var(--space-8));
  }
  .left {
    right: calc(100% + var(--space-8));
  }

  .bottom.align-center,
  .top.align-center {
    left: 50%;
    transform: translateX(-50%);
  }
  .bottom.align-start,
  .top.align-start {
    left: 0;
  }
  .bottom.align-end,
  .top.align-end {
    right: 0;
  }
  .left.align-center,
  .right.align-center {
    top: 50%;
    transform: translateY(-50%);
  }
  .left.align-start,
  .right.align-start {
    top: 0;
  }
  .left.align-end,
  .right.align-end {
    bottom: 0;
  }
</style>
