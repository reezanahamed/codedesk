<script lang="ts">
  import { RECONNECT_COUNTDOWN_TICK_MS } from '../../lib/constants'
  import { ssh, type Connection } from '../../lib/stores/ssh.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { type Tab } from '../../lib/stores/tabs.svelte'
  import Banner from '../../lib/ui/Banner.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import { secondsLeft } from '../../lib/utils/time'

  // Screen 21. Without the helper programs stop with the connection.
  let { tab, connection }: { tab: Tab; connection: Connection } = $props()

  let now = $state(Date.now())
  const status = $derived(connection.state)
  const seconds = $derived(connection.retryAt === null ? 0 : secondsLeft(connection.retryAt, now))

  $effect(() => {
    if (connection.retryAt === null) return
    now = Date.now()
    const timer = setInterval(() => (now = Date.now()), RECONNECT_COUNTDOWN_TICK_MS)
    return () => clearInterval(timer)
  })

  const hint = $derived.by(() => {
    if (!tab.keepRunning) return 'Programs that ran in this tab have stopped.'
    const program = tab.busy && tab.program
    return `${program || 'This terminal'} keeps running on the server — you'll see it again after reconnect`
  })

  const reconnect = () => void ssh.reconnect(connection)
</script>

{#if status.kind === 'reconnecting'}
  <Banner tone="warning" {hint} goodHint={tab.keepRunning}>
    Connection to {connection.name} lost.
    {connection.retryAt === null ? 'Reconnecting…' : `Reconnecting in ${seconds} s…`}
    (try {status.attempt} of {status.attempts})
    {#snippet actions()}
      {#if connection.retryAt !== null}
        <Button size="sm" onclick={reconnect}>Reconnect now</Button>
      {/if}
    {/snippet}
  </Banner>
{:else if status.kind === 'connecting'}
  <Banner tone="warning">
    Connecting to {connection.name}…
    {#snippet actions()}
      <Button size="sm" onclick={() => void ssh.disconnect(connection)}>Cancel</Button>
    {/snippet}
  </Banner>
{:else if status.kind === 'disconnected'}
  <Banner tone="warning" hint={status.error?.message}>
    {status.error
      ? `Couldn't reconnect to ${connection.name}.`
      : `Not connected to ${connection.name}.`}
    {#snippet actions()}
      <Button size="sm" onclick={() => void tabActions.requestClose(tab.id)}>Close tab</Button>
      <Button size="sm" variant="primary" onclick={reconnect}>
        {status.error ? 'Try again' : 'Connect'}
      </Button>
    {/snippet}
  </Banner>
{/if}
