<script lang="ts">
  import type { SshHost } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Menu from '../../lib/ui/Menu.svelte'
  import MenuItem from '../../lib/ui/MenuItem.svelte'

  interface Props {
    host: SshHost
    x: number
    y: number
    onclose: () => void
  }

  let { host, x, y, onclose }: Props = $props()

  const active = $derived(
    ssh.connectionsOfHost(host.id).some((c) => c.state.kind !== 'disconnected'),
  )
  const connection = $derived(ssh.connectionOfHost(host.id))
  const canInstall = $derived(
    connection?.state.kind === 'connected' &&
      (connection.helper.kind === 'declined' || connection.helper.kind === 'unavailable'),
  )
</script>

<div class="anchor" style:left="{x}px" style:top="{y}px">
  <Menu label="Server actions" {onclose}>
    <MenuItem onselect={() => void ssh.open(host)}>New terminal</MenuItem>
    {#if connection && canInstall}
      <MenuItem onselect={() => void ssh.installHelper(connection)}>
        Keep terminals running…
      </MenuItem>
    {/if}
    <MenuItem onselect={() => ssh.editHost(host)}>Edit…</MenuItem>
    <MenuItem disabled={!active} onselect={() => void ssh.disconnectHost(host.id)}>
      Disconnect
    </MenuItem>
    <MenuItem onselect={() => (ssh.removing = host)}>Remove…</MenuItem>
  </Menu>
</div>

<style>
  .anchor {
    position: fixed;
    z-index: var(--z-menu);
  }
</style>
