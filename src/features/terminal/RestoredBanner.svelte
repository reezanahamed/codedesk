<script lang="ts">
  import { agentContinueCommand } from '../../lib/ipc/agents'
  import { ptyWrite } from '../../lib/ipc/pty'
  import type { AppError } from '../../lib/ipc/types'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabs, type Tab } from '../../lib/stores/tabs.svelte'
  import Banner from '../../lib/ui/Banner.svelte'
  import Button from '../../lib/ui/Button.svelte'

  // Mockup screen 7: an agent ran in this tab before the app was closed.
  let { tab, agent }: { tab: Tab; agent: string } = $props()

  /** null = not known yet, or none for this agent. */
  let command = $state<string | null>(null)

  $effect(() => {
    const asked = agent
    command = null
    agentContinueCommand(asked)
      .then((found) => {
        if (asked === agent) command = found
      })
      // No command: the bar still says what ran here.
      .catch(() => {})
  })

  async function continueConversation() {
    if (!command || !tab.sessionId) return
    try {
      await ptyWrite(tab.sessionId, `${command}\r`)
      tabs.clearRestored(tab.id)
    } catch (error) {
      tabActions.onError("Couldn't continue the conversation", error as AppError)
    }
  }
</script>

<Banner icon="restore">
  Restored. <code>{agent}</code> was running here before you closed the app.
  {#snippet hintContent()}
    {#if command}The button runs <code>{command}</code>{/if}
  {/snippet}
  {#snippet actions()}
    <Button onclick={() => tabs.clearRestored(tab.id)}>Dismiss</Button>
    <Button
      variant="primary"
      disabled={!command || !tab.sessionId}
      onclick={() => void continueConversation()}
    >
      Continue conversation
    </Button>
  {/snippet}
</Banner>
