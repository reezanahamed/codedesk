<script lang="ts">
  import { onMount } from 'svelte'
  import type { AgentInfo } from '../../lib/ipc/agents'
  import { openExternalUrl } from '../../lib/ipc/opener'
  import type { AppError } from '../../lib/ipc/types'
  import { agents } from '../../lib/stores/agents.svelte'
  import Button from '../../lib/ui/Button.svelte'

  // ui-spec §5.16: which agents are installed. Welcome screen and Settings → Agents.
  /** `heading`: false where the page already says "Agents" (Settings). */
  let { heading = true }: { heading?: boolean } = $props()

  onMount(() => void agents.check())

  function stateText(agent: AgentInfo): string {
    if (agent.installed) return `✓ installed${agent.version ? ` · v${agent.version}` : ''}`
    return agent.missing ? `not installed · needs ${agent.missing.label}` : 'not installed'
  }

  function openLink(url: string) {
    openExternalUrl(url).catch((e: AppError) => agents.onError("Couldn't open the link", e))
  }
</script>

<section class="agents" aria-label="Agents" aria-busy={agents.checking}>
  {#if heading}<span class="heading">Agents</span>{/if}
  {#if agents.installed}
    {#each agents.installed as agent (agent.id)}
      {@const missing = agent.missing}
      <div class="row">
        <span class="name">{agent.id}</span>
        <span class="state" class:installed={agent.installed}>{stateText(agent)}</span>
        {#if agent.installed}
          <!-- Not "Update": the app doesn't know whether there is a newer version. -->
          <Button size="sm" onclick={() => agents.setup(agent.id, 'update')}>
            Check for updates
          </Button>
        {:else if missing}
          <Button size="sm" onclick={() => openLink(missing.url)}>Get {missing.label}</Button>
        {:else}
          <Button size="sm" variant="primary" onclick={() => agents.setup(agent.id, 'install')}>
            Install
          </Button>
        {/if}
      </div>
    {/each}
  {:else if agents.checkError}
    <div class="row">
      <span class="state">{agents.checkError.message}</span>
      <Button size="sm" onclick={() => void agents.check()}>Try again</Button>
    </div>
  {:else}
    <div class="row"><span class="state">Checking…</span></div>
  {/if}
</section>

<style>
  .agents {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
  }
  .heading {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-10);
    min-height: var(--agent-row-height);
    padding: 0 var(--space-6) 0 var(--space-12);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
  }
  .name {
    width: var(--agent-name-width);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .state {
    flex: 1;
    min-width: 0;
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  .installed {
    color: var(--success);
  }
</style>
