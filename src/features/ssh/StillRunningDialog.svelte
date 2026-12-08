<script lang="ts">
  import { ssh, type StillRunning } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import RunningSessionRow from './RunningSessionRow.svelte'

  // Screen 25.
  let { found }: { found: StillRunning } = $props()
</script>

<Dialog
  title="Still running on {found.connection.name}"
  focusActions
  oncancel={() => ssh.skipRunning()}
>
  <span>These terminals kept running while you were away.</span>
  <div class="list">
    {#each found.sessions as session (session.sessionId)}
      <RunningSessionRow connection={found.connection} {session} />
    {/each}
  </div>
  {#snippet actions()}
    <Button onclick={() => ssh.skipRunning()}>Not now</Button>
    <Button variant="primary" onclick={() => ssh.openRunning(found.connection, found.sessions)}>
      Open all
    </Button>
  {/snippet}
</Dialog>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--space-12);
    max-height: var(--dialog-list-max-height);
    overflow-y: auto;
  }
</style>
