<script lang="ts">
  import BrandMark from '../../lib/ui/BrandMark.svelte'
  import type { Snippet } from 'svelte'
  import { COMMAND_IDS } from '../../lib/commands/ids'
  import { commands } from '../../lib/commands/registry'
  import { layout } from '../../lib/stores/layout.svelte'
  import { openRecentPlace, recentPlaceKey, recentPlaceText } from '../../lib/stores/recent-places'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabs } from '../../lib/stores/tabs.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import { timeAgo } from '../../lib/utils/time'
  import WelcomeAction from './WelcomeAction.svelte'

  // Screen 1 (ui-spec §5.11). Recent: here in `--dir`, on servers in `--success` (#198).
  let { agentsList }: { agentsList: Snippet } = $props()

  function connectToServer() {
    layout.setActivity('ssh')
    tabs.openMain()
  }
</script>

<main class="welcome">
  <div class="content">
    {#if tabs.tabs.length > 0}
      <div>
        <Button size="sm" onclick={() => tabs.closeWelcome()}>← Back to your tabs</Button>
      </div>
    {/if}
    <div class="intro">
      <div class="brand">
        <BrandMark size="lg" />
        <h1 class="name">CodeDesk</h1>
      </div>
      <p class="tagline">
        A fast terminal for coding agents — on your computer and on your servers.
      </p>
    </div>

    <div class="actions">
      <WelcomeAction
        main
        icon="files"
        tone="accent"
        title="Open folder"
        text="Work on a project on this computer"
        shortcut={commands.shortcutOf(COMMAND_IDS.newTabInFolder)}
        onclick={() => void tabActions.newTabInFolder()}
      />
      <WelcomeAction
        icon="server"
        tone="success"
        title="Connect to server"
        text="Work on a server over SSH"
        onclick={connectToServer}
      />
      <WelcomeAction
        icon="terminal"
        tone="muted"
        title="Just a terminal"
        text="No folder, just a shell"
        shortcut={commands.shortcutOf(COMMAND_IDS.newTab)}
        onclick={() => void tabActions.open(null)}
      />
    </div>

    <!-- Empty on the very first launch, so the section is left out then. -->
    {#if serverFolders.recentEverywhere.length > 0}
      <section class="recent" aria-label="Recent folders">
        <span class="label">Recent</span>
        {#each serverFolders.recentEverywhere as item (recentPlaceKey(item))}
          {@const remote = item.kind === 'server'}
          <button type="button" class="recent-row" onclick={() => void openRecentPlace(item)}>
            <StatusDot tone={remote ? 'success' : 'off'} />
            <span class="path" class:remote>{recentPlaceText(item)}</span>
            <span class="when">{timeAgo(item.openedAt)}</span>
          </button>
        {/each}
      </section>
    {/if}

    {@render agentsList()}

    <p class="tip">
      Tip: run <code>claude</code> or <code>codex</code> in any tab.
    </p>
  </div>
</main>

<style>
  .welcome {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: auto;
  }
  .content {
    /* Centered, but the top stays reachable when it doesn't fit. */
    margin: auto;
    padding: var(--space-22) 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-22);
    width: var(--welcome-width);
  }
  .intro {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: var(--space-12);
  }
  .name {
    margin: 0;
    font-size: var(--font-size-display);
    font-weight: var(--font-weight-semibold);
    letter-spacing: var(--letter-spacing-tight);
  }
  .tagline {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-lg);
  }
  .actions,
  .recent {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
  }
  .recent {
    gap: var(--space-6);
  }
  .label {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  .recent-row {
    display: flex;
    align-items: center;
    gap: var(--space-10);
    height: var(--control-lg);
    padding: 0 var(--space-10);
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    text-align: left;
    cursor: pointer;
  }
  .recent-row:hover {
    background: var(--bg-hover);
  }
  .path {
    flex: 1;
    overflow: hidden;
    color: var(--dir);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .remote {
    color: var(--success);
  }
  .when {
    color: var(--text-dim);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
  }
  .tip {
    margin: 0;
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  code {
    color: var(--text-muted);
    font-family: var(--font-mono);
  }
</style>
