<script lang="ts">
  import { USAGE_OLD_MS } from '../../lib/constants'
  import { currentTime } from '../../lib/stores/clock.svelte'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import { CLAUDE_AGENT, usage } from '../../lib/stores/usage.svelte'
  import UsageBar from '../../lib/ui/UsageBar.svelte'
  import { timeAgo } from '../../lib/utils/time'
  import { shownWindow } from './usage-text'

  // Claude and Codex limits (ui-spec §5.4).
  const now = $derived(currentTime())
  const updated = $derived(Math.max(0, ...usage.agents.map((agent) => agent.updatedAtMs ?? 0)))
  const isOld = (updatedAtMs: number | null) =>
    updatedAtMs !== null && now - updatedAtMs > USAGE_OLD_MS
  const anyOld = $derived(usage.agents.some((agent) => isOld(agent.updatedAtMs)))

  async function disconnect() {
    if (await usage.disconnect()) {
      toasts.info('Claude usage disconnected', 'Your status line setting is back as it was.')
    }
  }
</script>

<section class="usage" aria-label="Usage limits">
  <div class="header">
    <span>usage</span>
    {#if updated}<span class="updated">updated {timeAgo(updated, now)}</span>{/if}
  </div>
  <div class="agents">
    {#each usage.agents as agent (agent.agent)}
      <div class="agent">
        <div class="head">
          <span class="name">{agent.agent}</span>
          {#if isOld(agent.updatedAtMs)}
            <span class="age">{timeAgo(agent.updatedAtMs ?? 0, now)}</span>
          {/if}
          {#if agent.agent === CLAUDE_AGENT && agent.connected}
            <button
              type="button"
              class="disconnect"
              aria-label="Disconnect Claude usage"
              disabled={usage.busy}
              onclick={disconnect}
            >
              Disconnect
            </button>
          {/if}
        </div>
        {#if !agent.connected}
          <div class="not-connected">
            <span>not connected</span>
            <button type="button" class="connect" onclick={() => usage.ask()}>Connect…</button>
          </div>
        {:else}
          {#each agent.windows as window (window.minutes)}
            <UsageBar owner={agent.agent} {...shownWindow(window, now)} />
          {:else}
            <p class="note">No numbers yet. They come with {agent.agent}'s next reply.</p>
          {/each}
        {/if}
      </div>
    {/each}
    {#if anyOld}
      <p class="note">Numbers come only from agents on this computer.</p>
    {/if}
  </div>
</section>

<style>
  .usage {
    flex-shrink: 0;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--usage-header-height);
    padding: 0 var(--space-12);
    border-top: var(--border-width) solid var(--border);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .updated {
    color: var(--text-dim);
  }
  .agents {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
    padding: var(--space-4) var(--space-12) var(--space-14);
  }
  .agent {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  .head,
  .not-connected {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-8);
  }
  .name {
    color: var(--text);
  }
  .age {
    flex: 1;
    color: var(--text-dim);
    font-size: var(--font-size-2xs);
  }
  .not-connected,
  .note {
    color: var(--text-dim);
    font-size: var(--font-size-sm);
  }
  .note {
    margin: 0;
    font-family: var(--font-ui);
  }
  .disconnect {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-family: var(--font-ui);
    font-size: var(--font-size-2xs);
    cursor: pointer;
    opacity: 0;
  }
  .agent:hover .disconnect,
  .disconnect:focus-visible {
    opacity: 1;
  }
  .disconnect:hover {
    color: var(--danger);
  }
  .connect {
    height: var(--control-xs);
    padding: 0 var(--space-8);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--accent);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    cursor: pointer;
  }
</style>
