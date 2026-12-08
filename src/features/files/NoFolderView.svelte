<script lang="ts">
  import { folders } from '../../lib/stores/folders.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabs } from '../../lib/stores/tabs.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'

  // Screen 11. A tab's shell can't change folder from outside, so a folder
  // opens in a new tab (like the + menu). A server tab shows its home folder
  // once the server answered; until then this, with the server's picker.
  const server = $derived(tabs.active?.server ?? null)
</script>

<EmptyState
  icon="files"
  title="No folder in this tab"
  text={server
    ? `Open a folder on ${server} to see its files here.`
    : 'Open a folder to see its files here. The terminal works without one.'}
>
  <Button size="md" onclick={() => void tabActions.newTabInFolder()}>Open folder…</Button>
  {#if !server && folders.recentShown.length > 0}
    <span class="label">Recent</span>
    {#each folders.recentShown as item (item.path)}
      <button type="button" class="recent" onclick={() => void tabActions.open(item.path)}>
        {folders.display(item.path)}
      </button>
    {/each}
  {/if}
</EmptyState>

<style>
  .label {
    margin-top: var(--space-16);
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
  .recent {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--dir);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    cursor: pointer;
  }
  .recent:hover {
    text-decoration: underline;
  }
</style>
