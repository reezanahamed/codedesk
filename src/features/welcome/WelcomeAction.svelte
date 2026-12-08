<script lang="ts">
  import Icon from '../../lib/icons/Icon.svelte'
  import type { IconName } from '../../lib/icons/icons'
  import Kbd from '../../lib/ui/Kbd.svelte'

  interface Props {
    icon: IconName
    /** Icon tile color (mockup: folder = accent, server = success, terminal = muted). */
    tone: 'accent' | 'success' | 'muted'
    title: string
    text: string
    shortcut?: string
    /** The first row is highlighted (stronger border, panel background). */
    main?: boolean
    onclick: () => void
  }

  let { icon, tone, title, text, shortcut, main = false, onclick }: Props = $props()
</script>

<button type="button" class="action" class:main {onclick}>
  <span class="tile tone-{tone}"><Icon name={icon} size="var(--icon-lg)" /></span>
  <span class="words">
    <span class="title">{title}</span>
    <span class="text">{text}</span>
  </span>
  {#if shortcut}<Kbd keys={shortcut} />{/if}
</button>

<style>
  .action {
    display: flex;
    align-items: center;
    gap: var(--space-14);
    padding: var(--space-14) var(--space-16);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--text);
    font-family: var(--font-ui);
    text-align: left;
    cursor: pointer;
    transition:
      background var(--dur-fast),
      border-color var(--dur-fast);
  }
  .action:hover {
    background: var(--bg-hover);
  }
  .main {
    border-color: var(--border-strong);
    background: var(--bg-panel);
  }
  .tile {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--welcome-tile-size);
    height: var(--welcome-tile-size);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .tone-accent {
    color: var(--accent);
  }
  .tone-success {
    color: var(--success);
  }
  .tone-muted {
    color: var(--text-muted);
  }
  .words {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .title {
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }
  .text {
    color: var(--text-muted);
    font-size: var(--font-size-code);
  }
</style>
