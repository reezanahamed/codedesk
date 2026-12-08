<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    onselect: () => void
    /** Shortcut shown on the right. */
    shortcut?: string
    /** Smaller row with mono text (lists of folders / hosts). */
    compact?: boolean
    /** Shown but can't be chosen (e.g. a feature that isn't built yet). */
    disabled?: boolean
    children: Snippet
  }

  let { onselect, shortcut, compact = false, disabled = false, children }: Props = $props()
</script>

<button
  type="button"
  class="item"
  class:compact
  role="menuitem"
  tabindex="-1"
  {disabled}
  aria-disabled={disabled}
  onclick={onselect}
>
  <span class="content">{@render children()}</span>
  {#if shortcut}<span class="shortcut">{shortcut}</span>{/if}
</button>

<style>
  .item {
    display: flex;
    align-items: center;
    gap: var(--space-10);
    height: var(--menu-item-height);
    padding: 0 var(--space-10);
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font-family: var(--font-ui);
    font-size: var(--ui-font-size);
    text-align: left;
    cursor: pointer;
  }
  .item:disabled {
    cursor: default;
  }
  .item:not(:disabled):hover,
  .item:focus {
    background: var(--bg-selected);
    outline: none;
  }
  .compact {
    height: var(--menu-item-height-sm);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .content {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-8);
    min-width: 0;
  }
  .shortcut {
    flex-shrink: 0;
    white-space: nowrap;
    color: var(--text-dim);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
  }
</style>
