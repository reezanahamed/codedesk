<script lang="ts">
  import { ENCODING_LABEL } from '../../lib/constants'
  import { files } from '../../lib/stores/files.svelte'
  import {
    AGENT_STATE_LABELS,
    AGENT_STATE_TONES,
    tabFolder,
    tabPlace,
    tabs,
  } from '../../lib/stores/tabs.svelte'
  import { roundTrips } from '../../lib/stores/round-trip.svelte'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { connectionText, connectionTone, ssh } from '../../lib/stores/ssh.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import SessionStatus from '../usage/SessionStatus.svelte'

  const COUNTED = ['working', 'needs', 'done'] as const
  const connection = $derived(ssh.shown)
  const branch = $derived(files.view(tabFolder(tabs.active))?.branch ?? null)
  const place = $derived(
    tabPlace(tabs.active, tabs.active && serverFolders.homeAt(tabs.active.location)),
  )
  const connectedId = $derived(
    connection?.state.kind === 'connected' ? connection.connectionId : null,
  )
  /** "connected · 24 ms" (workflow 07 step 6). */
  const roundTrip = $derived(connectedId ? roundTrips.ms.get(connectedId) : undefined)

  // Measure the shown server while it is connected.
  $effect(() => {
    if (connectedId) return roundTrips.watch(connectedId)
  })
</script>

<footer class="statusbar">
  <span class="mono">{place}</span>
  {#if branch}<span title="Git branch">{branch}</span>{/if}
  {#each COUNTED as state (state)}
    <span class="item">
      <StatusDot tone={AGENT_STATE_TONES[state]} />
      {tabs.count(state)}
      {AGENT_STATE_LABELS[state]}
    </span>
  {/each}
  <div class="spacer"></div>
  <SessionStatus />
  {#if connection}
    <span class="item">
      <StatusDot tone={connectionTone(connection)} />
      SSH: {connection.name}
      {connectionText(connection)}{#if roundTrip !== undefined}&nbsp;· {roundTrip} ms{/if}
    </span>
  {/if}
  <span>{ENCODING_LABEL}</span>
</footer>

<style>
  .statusbar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-18);
    height: var(--statusbar-height);
    padding: 0 var(--space-14);
    border-top: var(--border-width) solid var(--border);
    background: var(--bg-panel);
    color: var(--text-muted);
    font-size: var(--font-size-md);
    white-space: nowrap;
    overflow: hidden;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .item {
    display: flex;
    align-items: center;
    gap: var(--space-6);
  }
  .spacer {
    flex: 1;
  }
</style>
