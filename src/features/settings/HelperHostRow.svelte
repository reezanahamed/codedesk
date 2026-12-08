<script lang="ts">
  import type { HelperHost } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import SettingRow from './SettingRow.svelte'

  /** One server with the helper; Remove works while it is connected. */
  let { host, onremove }: { host: HelperHost; onremove: () => void } = $props()

  const connected = $derived(ssh.connectionOfHost(host.hostId)?.state.kind === 'connected')
  const hint = $derived(
    // Not the version: the app only knows its own, not the one running there (review v0.6.0 #10).
    'Helper installed in ~/.aterm' + (connected ? '' : ` · connect to ${host.name} to remove it`),
  )
</script>

<SettingRow label={host.name} {hint}>
  <Button size="sm" disabled={!connected} onclick={onremove}>Remove</Button>
</SettingRow>
