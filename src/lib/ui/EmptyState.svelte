<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from '../icons/Icon.svelte'
  import type { IconName } from '../icons/icons'

  interface Props {
    icon?: IconName
    iconTone?: 'dim' | 'warning'
    /** In the middle of the panel (viewer) instead of near its top (sidebar). */
    centered?: boolean
    title: string
    text?: string
    /** Buttons and extra content below the text. */
    children?: Snippet
  }

  let { icon, iconTone = 'dim', centered = false, title, text, children }: Props = $props()
</script>

<div class="empty" class:centered>
  {#if icon}
    <span class="icon {iconTone}"><Icon name={icon} size="var(--icon-2xl)" /></span>
  {/if}
  <span class="title">{title}</span>
  {#if text}<span class="text">{text}</span>{/if}
  {@render children?.()}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-10);
    padding: var(--space-48) var(--space-22) 0;
    font-family: var(--font-ui);
    text-align: center;
  }
  .centered {
    flex: 1;
    justify-content: center;
    padding: var(--space-22);
  }
  .centered .title {
    font-size: var(--font-size-lg);
  }
  .dim {
    color: var(--text-dim);
  }
  .warning {
    color: var(--warning);
  }
  .title {
    color: var(--text);
    font-size: var(--font-size-base);
  }
  .text {
    color: var(--text-dim);
    font-size: var(--font-size-md);
    line-height: var(--space-18);
  }
</style>
