<script lang="ts">
  import BrandMark from '../../lib/ui/BrandMark.svelte'
  import { onMount } from 'svelte'
  import {
    closeWindow,
    isWindowMaximized,
    minimizeWindow,
    toggleMaximizeWindow,
  } from '../../lib/ipc/window'
  import type { AppError } from '../../lib/ipc/types'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import Tooltip from '../../lib/ui/Tooltip.svelte'

  interface Props {
    /** Current folder (mono, after the app name). A label only. */
    folder?: string
    /** The logo and name: opens the welcome screen (13.4b). */
    onhomeclick?: () => void
  }

  let { folder, onhomeclick }: Props = $props()
  let maximized = $state(false)

  async function refreshMaximized() {
    try {
      maximized = await isWindowMaximized()
    } catch {
      // Only changes an icon; not worth a popup.
    }
  }

  function windowAction(action: () => Promise<void>, failure: string) {
    action().catch((error: AppError) => toasts.error(failure, error))
  }

  onMount(() => {
    void refreshMaximized()
  })
</script>

<!-- The window is moved by dragging any element with data-tauri-drag-region
     (Tauri handles it, incl. double-click to maximize). Buttons stay clickable. -->
<svelte:window onresize={refreshMaximized} />

<header class="titlebar" data-tauri-drag-region>
  <!-- The logo is the way home, as in most apps (13.4b). -->
  <Tooltip text="Welcome screen" align="start">
    <button type="button" class="home" aria-label="CodeDesk: welcome screen" onclick={onhomeclick}>
      <BrandMark />
      <span class="name">CodeDesk</span>
    </button>
  </Tooltip>
  {#if folder}
    <span class="folder" data-tauri-drag-region>{folder}</span>
  {/if}
  <div class="spacer" data-tauri-drag-region></div>
  <div class="controls">
    <IconButton
      size="window"
      icon="minimize"
      label="Minimize"
      tooltipAlign="end"
      onclick={() => windowAction(minimizeWindow, "Couldn't minimize the window")}
    />
    <IconButton
      size="window"
      icon={maximized ? 'window-restore' : 'maximize'}
      label={maximized ? 'Restore' : 'Maximize'}
      tooltipAlign="end"
      onclick={() => windowAction(toggleMaximizeWindow, "Couldn't resize the window")}
    />
    <IconButton
      size="window"
      icon="close"
      label="Close"
      tooltipAlign="end"
      onclick={() => windowAction(closeWindow, "Couldn't close the window")}
    />
  </div>
</header>

<style>
  .titlebar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-8);
    height: var(--titlebar-height);
    padding: 0 var(--space-4) 0 var(--space-8);
    border-bottom: var(--border-width) solid var(--border);
    background: var(--bg-panel);
    user-select: none;
    -webkit-user-select: none;
  }

  .home {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    padding: var(--space-2) var(--space-6);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .home:hover {
    background: var(--bg-hover);
  }

  .name {
    font-weight: var(--font-weight-semibold);
  }

  .folder {
    padding: var(--space-2) var(--space-4);
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
  }

  .spacer {
    flex: 1;
    align-self: stretch;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }
</style>
