<script lang="ts">
  import type { HelperPolicy } from '../../lib/ipc/settings'
  import { sshHelperHosts, sshRemoveHelper, type HelperHost } from '../../lib/ipc/ssh'
  import type { AppError } from '../../lib/ipc/types'
  import { settings } from '../../lib/stores/settings.svelte'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Segmented from '../../lib/ui/Segmented.svelte'
  import HelperHostRow from './HelperHostRow.svelte'
  import RemoveHelperDialog from './RemoveHelperDialog.svelte'
  import SettingRow from './SettingRow.svelte'

  let hosts = $state.raw<HelperHost[]>([])
  let removing = $state<HelperHost | null>(null)
  let busy = $state(false)

  async function load() {
    try {
      hosts = await sshHelperHosts()
    } catch (error) {
      settings.onError("Couldn't list the servers with the helper", error as AppError)
    }
  }

  // Again whenever a connection's helper changes (installed somewhere new).
  $effect(() => {
    void ssh.connections.map((connection) => connection.helper.kind).join()
    void load()
  })

  async function remove(host: HelperHost) {
    const connection = ssh.connectionOfHost(host.hostId)
    if (connection?.state.kind !== 'connected') {
      // It disconnected while the question was open.
      removing = null
      const message = `Connect to ${host.name} first: the helper is removed over the connection.`
      settings.onError(`Couldn't remove the helper from ${host.name}`, {
        code: 'ssh_not_connected',
        message,
      })
      return
    }
    busy = true
    try {
      await sshRemoveHelper(connection.connectionId, host.hostId)
    } catch (error) {
      settings.onError(`Couldn't remove the helper from ${host.name}`, error as AppError)
    }
    busy = false
    removing = null
    await load()
  }

  const POLICIES: { value: HelperPolicy; label: string }[] = [
    { value: 'ask', label: 'Ask' },
    { value: 'always', label: 'Always' },
    { value: 'never', label: 'Never' },
  ]
</script>

<SettingRow
  label="Install helper on new servers"
  hint="Keeps terminals alive when the connection drops"
>
  <Segmented
    inline
    label="Install helper on new servers"
    options={POLICIES}
    value={settings.value.ssh.helperPolicy}
    onchange={(policy) => void settings.set('ssh.helperPolicy', policy)}
  />
</SettingRow>

{#each hosts as host (host.hostId)}
  <HelperHostRow {host} onremove={() => (removing = host)} />
{/each}

{#if removing}
  {@const host = removing}
  <RemoveHelperDialog
    name={host.name}
    {busy}
    onconfirm={() => void remove(host)}
    oncancel={() => (removing = null)}
  />
{/if}
