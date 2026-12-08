<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from '../icons/Icon.svelte'
  import type { IconName } from '../icons/icons'
  import StatusDot from './StatusDot.svelte'

  /** Bar over a terminal (ui-spec §5.14): icon, text with a hint, buttons. */
  interface Props {
    icon?: IconName
    /** `warning`: yellow bar with a dot (connection lost). */
    tone?: 'normal' | 'warning'
    hint?: string
    /** A hint with markup (e.g. `<code>`), in place of `hint`. */
    hintContent?: Snippet
    /** The hint is good news. */
    goodHint?: boolean
    children: Snippet
    actions: Snippet
  }

  let {
    icon = 'info',
    tone = 'normal',
    hint,
    hintContent,
    goodHint = false,
    children,
    actions,
  }: Props = $props()
</script>

<div class="banner {tone}" role="status">
  {#if tone === 'warning'}
    <StatusDot tone="warning" size="md" />
  {:else}
    <span class="icon"><Icon name={icon} size="var(--icon-sm)" /></span>
  {/if}
  <div class="text">
    <span>{@render children()}</span>
    {#if hintContent}
      <span class="hint" class:good={goodHint}>{@render hintContent()}</span>
    {:else if hint}
      <span class="hint" class:good={goodHint}>{hint}</span>
    {/if}
  </div>
  {@render actions()}
</div>

<style>
  .hint.good {
    color: var(--success);
  }
  .banner {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-12);
    padding: var(--space-10) var(--space-16);
    border-bottom: var(--border-width) solid var(--border);
    background: var(--bg-banner);
  }
  .warning {
    border-color: var(--border-warning);
    background: var(--bg-warning);
  }
  .icon {
    display: flex;
    color: var(--text-muted);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .text :global(code) {
    font-family: var(--font-mono);
  }
  .hint {
    color: var(--text-dim);
    font-size: var(--font-size-sm);
  }
</style>
