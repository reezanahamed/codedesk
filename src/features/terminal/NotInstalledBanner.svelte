<script lang="ts">
  import { agents } from '../../lib/stores/agents.svelte'
  import { tabs, type Tab } from '../../lib/stores/tabs.svelte'
  import Banner from '../../lib/ui/Banner.svelte'
  import Button from '../../lib/ui/Button.svelte'

  // Mockup screen 28: the shell said "command not found" for a known agent.
  let { tab, agent }: { tab: Tab; agent: string } = $props()

  function install() {
    // First: removing the bar also clears its `agent`.
    agents.setup(agent, 'install', tab)
    tabs.setMissingAgent(tab.id, null)
  }
</script>

<Banner hint="Install runs the official command in a new tab, so you can see what happens.">
  <code>{agent}</code> is not installed on {tab.server ?? 'this computer'}.
  {#snippet actions()}
    <Button onclick={() => tabs.setMissingAgent(tab.id, null)}>Dismiss</Button>
    <Button variant="primary" onclick={install}>Install {agent}</Button>
  {/snippet}
</Banner>
