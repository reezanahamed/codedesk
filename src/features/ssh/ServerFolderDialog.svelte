<script lang="ts">
  import { serverFolders, type FolderPick } from '../../lib/stores/server-folders.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import { timeAgo } from '../../lib/utils/time'

  // Screen 19: type a path, or pick a recent folder / a folder in the path.
  let { pick }: { pick: FolderPick } = $props()

  const listed = $derived(serverFolders.listed)
  const atTop = $derived(listed?.dir === '/')

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing) return
    event.preventDefault()
    void serverFolders.choose()
  }
</script>

<Dialog title="Open folder on {pick.host}" oncancel={() => serverFolders.cancel()}>
  <div class="picker">
    <input
      class="path"
      aria-label="Folder path"
      value={serverFolders.input}
      oninput={(event) => serverFolders.type(event.currentTarget.value)}
      {onkeydown}
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
    />
    {#if serverFolders.openError}
      <span class="error" role="alert">{serverFolders.openError.message}</span>
    {/if}

    {#if serverFolders.recentHere.length > 0}
      <span class="label">Recent on this server</span>
      <div class="list">
        {#each serverFolders.recentHere as item (item.path)}
          <button type="button" class="row" onclick={() => void serverFolders.choose(item.path)}>
            <span class="dir">{item.path}</span>
            <span class="when">{timeAgo(item.openedAt)}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if listed}
      <span class="label">Folders in {listed.dir || '~/'}</span>
      <div class="list scroll">
        {#if !atTop}
          <button type="button" class="row dim" onclick={() => void serverFolders.up()}>../</button>
        {/if}
        {#each serverFolders.shown as name (name)}
          <button type="button" class="row dir" onclick={() => void serverFolders.enter(name)}>
            {name}/
          </button>
        {/each}
        {#if listed.error}
          <span class="note">{listed.error.message}</span>
        {:else if serverFolders.shown.length === 0}
          <span class="note">No folders here</span>
        {/if}
      </div>
    {/if}
  </div>
  {#snippet actions()}
    <Button onclick={() => serverFolders.cancel()}>Cancel</Button>
    <Button variant="primary" onclick={() => void serverFolders.choose()}>Open</Button>
  {/snippet}
</Dialog>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
    width: var(--picker-width);
    max-width: 100%;
  }
  .path {
    height: var(--picker-input-height);
    box-sizing: border-box;
    padding: 0 var(--space-10);
    border: var(--border-width) solid var(--accent);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    outline: none;
  }
  .label {
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
  .list {
    display: flex;
    flex-direction: column;
  }
  .scroll {
    max-height: var(--picker-list-max-height);
    overflow-y: auto;
  }
  .row {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-10);
    height: var(--picker-row-height);
    padding: 0 var(--space-10);
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    text-align: left;
    cursor: pointer;
  }
  .row:hover,
  .row:focus-visible {
    background: var(--bg-hover);
    outline: none;
  }
  .dir {
    color: var(--dir);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dim {
    color: var(--text-dim);
  }
  .when {
    margin-left: auto;
    flex-shrink: 0;
    color: var(--text-dim);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
  }
  .note {
    padding: 0 var(--space-10);
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  .error {
    color: var(--danger);
    font-size: var(--font-size-md);
  }
</style>
