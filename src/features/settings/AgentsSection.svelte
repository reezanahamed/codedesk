<script lang="ts">
  import { settings } from '../../lib/stores/settings.svelte'
  import { usage } from '../../lib/stores/usage.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Switch from '../../lib/ui/Switch.svelte'
  import AgentsList from '../agents/AgentsList.svelte'
  import SettingRow from './SettingRow.svelte'

  // Settings → Agents (mockup screen 26).
  const agents = $derived(settings.value.agents)
  const claudeConnected = $derived(usage.claude?.connected === true)
</script>

<div class="list"><AgentsList heading={false} /></div>
<SettingRow label="Show usage panel" hint="Claude and Codex 5-hour and weekly limits, bottom left">
  <Switch
    label="Show usage panel"
    checked={agents.usagePanel}
    onchange={(on) => void settings.set('agents.usagePanel', on)}
  />
</SettingRow>
<SettingRow
  label="Claude usage"
  hint={claudeConnected
    ? 'Connected — reads limits from Claude Code’s status line'
    : 'Not connected'}
>
  {#if claudeConnected}
    <Button
      size="sm"
      variant="danger"
      disabled={usage.busy}
      onclick={() => void usage.disconnect()}
    >
      Disconnect
    </Button>
  {:else}
    <Button size="sm" disabled={usage.busy || !usage.claude} onclick={() => usage.ask()}>
      Connect…
    </Button>
  {/if}
</SettingRow>
<SettingRow label="Codex usage" hint="Reads Codex’s own usage files automatically">
  <Switch
    label="Codex usage"
    checked={agents.codexUsage}
    onchange={(on) => void settings.set('agents.codexUsage', on)}
  />
</SettingRow>

<style>
  .list {
    padding: var(--space-14) 0;
    border-bottom: var(--border-width) solid var(--border);
  }
</style>
