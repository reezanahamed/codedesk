<script lang="ts">
  import { untrack } from 'svelte'
  import { SERVER_SESSIONS_POLL_MS, SSH_DEFAULT_PORT } from '../../lib/constants'
  import type { SshHost } from '../../lib/ipc/ssh'
  import { connectionText, connectionTone, ssh } from '../../lib/stores/ssh.svelte'
  import { tabs } from '../../lib/stores/tabs.svelte'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import { formatCount } from '../../lib/utils/format'
  import Button from '../../lib/ui/Button.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import HostMenu from './HostMenu.svelte'
  import RunningSessionRow from './RunningSessionRow.svelte'

  // Screens 12, 13 and 18 (ui-spec §5.8).
  let menu = $state<{ host: SshHost; x: number; y: number } | null>(null)

  // A closed tab can have left something running.
  $effect(() => {
    void tabs.tabs.length
    const refresh = () => void ssh.refreshAllRunning()
    untrack(refresh)
    const timer = setInterval(refresh, SERVER_SESSIONS_POLL_MS)
    return () => clearInterval(timer)
  })

  function address(host: SshHost): string {
    const port = host.port === SSH_DEFAULT_PORT ? '' : `:${host.port}`
    return `${host.user}@${host.host}${port}`
  }

  async function importAll() {
    const { imported, skipped } = await ssh.importConfig()
    if (imported > 0) toasts.info(`${formatCount(imported, 'server')} imported`)
    else if (skipped === 0) toasts.info('Nothing to import', 'No new servers in ~/.ssh/config.')
  }
</script>

<div class="header">
  <span class="title">ssh hosts</span>
  <IconButton icon="plus" label="Add host" onclick={() => ssh.newHost()} />
</div>

<div class="content">
  {#if ssh.hosts.length === 0}
    <EmptyState
      icon="server"
      title="No servers yet"
      text="Add a server, or import the ones already in your ~/.ssh/config."
    />
  {/if}
  <ul aria-label="Saved servers">
    {#each ssh.hosts as host (host.id)}
      {@const connection = ssh.connectionOfHost(host.id)}
      <li class="host">
        <button
          type="button"
          class="open"
          disabled={connection?.state.kind === 'connecting'}
          title="New terminal on {host.name}"
          onclick={() => void ssh.open(host)}
          oncontextmenu={(event) => {
            event.preventDefault()
            menu = { host, x: event.clientX, y: event.clientY }
          }}
        >
          <span class="line">
            <StatusDot tone={connectionTone(connection)} />
            <span class="name">{host.name}</span>
          </span>
          <span class="address">{address(host)}</span>
          {#if connection}
            <span class="address">{connectionText(connection)}</span>
          {/if}
        </button>
        {#if connection?.state.kind === 'connecting'}
          <IconButton
            icon="close"
            label="Cancel connecting to {host.name}"
            tooltipAlign="end"
            onclick={() => void ssh.disconnect(connection)}
          />
        {:else}
          <IconButton
            icon="more"
            label="Actions for {host.name}"
            tooltipAlign="end"
            expanded={menu?.host.id === host.id}
            onclick={(event) => (menu = { host, x: event.clientX, y: event.clientY })}
          />
        {/if}
      </li>
      {#each ssh.connectionsOfHost(host.id) as running (running.connectionId)}
        {#each ssh.runningOn(running.connectionId) as session (session.sessionId)}
          <li class="running"><RunningSessionRow connection={running} {session} /></li>
        {/each}
      {/each}
    {/each}
  </ul>

  {#if ssh.configHosts.length > 0}
    <span class="label">from ~/.ssh/config</span>
    <ul aria-label="From ~/.ssh/config">
      {#each ssh.configHosts as { host, needsProxy } (host.name)}
        <li>
          <button
            type="button"
            class="config"
            disabled={needsProxy}
            title={needsProxy ? 'Needs a jump host: not possible yet' : 'Add this server'}
            onclick={() => ssh.editHost(host, false)}
          >
            <StatusDot tone="off" />
            <span class="name">{host.name}</span>
            <span class="address">{needsProxy ? 'needs a jump host' : address(host)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="actions">
    <Button onclick={() => ssh.newHost()}>+ Add host</Button>
    <button type="button" class="import" onclick={() => void importAll()}>
      Import from ~/.ssh/config
    </button>
  </div>
</div>

{#if menu}
  <HostMenu host={menu.host} x={menu.x} y={menu.y} onclose={() => (menu = null)} />
{/if}

<style>
  .header {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    height: var(--panel-header-height);
    padding: 0 var(--space-6) 0 var(--space-12);
    border-bottom: var(--border-width) solid var(--border);
  }
  .title {
    flex: 1;
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  ul {
    margin: 0;
    padding: var(--space-6) 0;
    list-style: none;
  }
  .host {
    display: flex;
    align-items: center;
    padding-right: var(--space-6);
  }
  .running {
    padding: var(--space-4) var(--space-12) var(--space-4) var(--space-22);
  }
  .host:hover,
  .config:not(:disabled):hover {
    background: var(--bg-hover);
  }
  .open,
  .config {
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .open:disabled,
  .config:disabled {
    cursor: default;
  }
  .open {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-6) 0 var(--space-6) var(--space-12);
  }
  .line,
  .config {
    display: flex;
    align-items: center;
    gap: var(--space-8);
  }
  .config {
    width: 100%;
    height: var(--control-sm);
    padding: 0 var(--space-12);
    color: var(--text-muted);
  }
  .name,
  .address {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .config .name {
    flex: 1;
  }
  .address {
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
  .open .address {
    padding-left: var(--space-14);
  }
  .label {
    padding: 0 var(--space-12);
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    padding: var(--space-12);
  }
  .import {
    height: var(--button-height-sm);
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-size: var(--font-size-md);
    cursor: pointer;
  }
  .import:hover {
    color: var(--text);
  }
</style>
