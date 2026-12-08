<script lang="ts">
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import { tabActions, type PendingClose } from '../../lib/stores/tab-actions.svelte'
  import { tabLabel, tabs } from '../../lib/stores/tabs.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'

  // Screen 24. "Keep" has the focus first: a stray Enter stops nothing.
  let { pending }: { pending: PendingClose } = $props()

  const tab = $derived(tabs.get(pending.tabId))
  const connected = $derived(tab && ssh.connectionOf(tab)?.state.kind === 'connected')
</script>

<Dialog
  title="{pending.program} is still running on {tab?.server}"
  alert
  oncancel={() => tabActions.cancelClose()}
>
  <span>
    You're closing the tab <code>{tab && tabLabel(tab, serverFolders.homeAt(tab.location))}</code>.
    What should happen to
    {pending.program}?
  </span>
  <button type="button" class="option keep" onclick={() => void tabActions.keepAndClose()}>
    <span>Keep it running in the background</span>
    <small>Come back any time from the SSH hosts list</small>
  </button>
  <button
    type="button"
    class="option stop"
    disabled={!connected}
    onclick={() => tabActions.confirmClose()}
  >
    <span>Stop {pending.program} and close</span>
    <small>
      {connected
        ? 'Unfinished work in this session is stopped'
        : 'Needs a connection to the server'}
    </small>
  </button>
  {#snippet actions()}
    <Button onclick={() => tabActions.cancelClose()}>Cancel</Button>
  {/snippet}
</Dialog>

<style>
  code {
    color: var(--text);
    font-family: var(--font-mono);
  }
  .option {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-12);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .option:not(:disabled):hover {
    background: var(--bg-hover);
  }
  .option:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .keep {
    border-color: var(--accent);
  }
  .stop span {
    color: var(--danger);
  }
  small {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
