<script lang="ts">
  import type { StoppedProgram } from '../../lib/stores/close-app.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import { formatCount } from '../../lib/utils/format'

  /**
   * Close-app warning (workflow 11, screen 6): what closing stops, and which
   * server tabs keep running. Cancel has focus first, so a stray Enter keeps it.
   */
  interface Props {
    stopped: StoppedProgram[]
    keptServers: string[]
    /** Asked by "Restart now" of an update, not by the close button. */
    restart?: boolean
    onconfirm: () => void
    oncancel: () => void
  }

  let { stopped, keptServers, restart = false, onconfirm, oncancel }: Props = $props()

  const words = $derived(
    restart
      ? { title: 'Restart CodeDesk?', doing: 'Restarting', confirm: 'Restart anyway' }
      : { title: 'Close CodeDesk?', doing: 'Closing', confirm: 'Close anyway' },
  )

  /** The last one finished while the question was open. */
  const NOTHING_RUNS = 'Nothing runs any more: nothing will stop.'

  const intro = $derived.by(() => {
    if (stopped.length === 0) return NOTHING_RUNS
    const what = stopped.every((program) => program.isAgent) ? 'agent' : 'program'
    const verb = stopped.length === 1 ? 'is' : 'are'
    const where = stopped.some((program) => program.remote) ? '' : ' on this computer'
    return `${formatCount(stopped.length, what)} ${verb} still running${where}:`
  })
</script>

<Dialog title={words.title} {oncancel} alert>
  <p class="text">{intro}</p>
  {#if stopped.length > 0}
    <ul class="list">
      {#each stopped as program, i (i)}
        <li class="row">
          <StatusDot tone={program.tone} />
          <span class="label">{program.label}</span>
          <span class="state {program.tone}">{program.state}</span>
        </li>
      {/each}
    </ul>
    <p class="warn">{words.doing} the app stops {stopped.length === 1 ? 'it' : 'them'}.</p>
  {/if}
  {#each keptServers as server (server)}
    <p class="kept"><StatusDot tone="success" />{server} tabs keep running on the server.</p>
  {/each}
  {#snippet actions()}
    <Button onclick={oncancel}>Cancel</Button>
    <Button variant="danger" onclick={onconfirm}>{words.confirm}</Button>
  {/snippet}
</Dialog>

<style>
  .text,
  .warn,
  .kept {
    margin: 0;
  }
  .warn {
    color: var(--text);
  }
  .text,
  .kept {
    color: var(--text-muted);
  }
  .kept {
    display: flex;
    align-items: center;
    gap: var(--space-8);
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-base);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-10);
    height: var(--dialog-row-height);
    padding: 0 var(--space-12);
  }
  .row + .row {
    border-top: var(--border-width) solid var(--border);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    font-size: var(--font-size-sm);
  }
  .accent {
    color: var(--accent);
  }
  .warning {
    color: var(--warning);
  }
  .danger {
    color: var(--danger);
  }
  .muted,
  .success,
  .off {
    color: var(--text-muted);
  }
</style>
