<script lang="ts">
  import { SERVER_SESSION_QUIET_MS, UNKNOWN_PROGRAM_LABEL } from '../../lib/constants'
  import type { ConnectionInfo, RunningSession } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import { folderName } from '../../lib/utils/paths'
  import { duration } from '../../lib/utils/time'

  /** A program that runs on a server and isn't shown here (screen 25, hosts view). */
  let { connection, session }: { connection: ConnectionInfo; session: RunningSession } = $props()

  /** Stopping can lose work: it needs a second click. */
  let sure = $state(false)

  const working = $derived(!session.isShell && session.quietMs < SERVER_SESSION_QUIET_MS)
  const label = $derived.by(() => {
    const place = session.folder ? `:${folderName(session.folder)}` : ''
    return `${session.program ?? UNKNOWN_PROGRAM_LABEL} · ${connection.name}${place}`
  })
  const details = $derived.by(() => {
    const state = session.isShell
      ? 'idle'
      : working
        ? 'working'
        : `quiet for ${duration(session.quietMs)}`
    const texts = [session.folder, state, `running ${duration(session.runningMs)}`]
    if (session.elsewhere) texts.push('open in another app')
    return texts.filter(Boolean).join(' · ')
  })
</script>

<div class="row">
  <StatusDot tone={working ? 'accent' : 'muted'} />
  <div class="text">
    <span class="name" title={label}>{label}</span>
    <span class="details" title={details}>{details}</span>
  </div>
  <Button
    size="sm"
    variant={sure ? 'danger' : 'subtle'}
    onclick={() => (sure ? void ssh.stopRunning(connection, session) : (sure = true))}
  >
    {sure ? 'Really stop?' : 'Stop'}
  </Button>
  <Button size="sm" onclick={() => ssh.openRunning(connection, [session])}>Open</Button>
</div>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-8);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .name,
  .details {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .details {
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
</style>
