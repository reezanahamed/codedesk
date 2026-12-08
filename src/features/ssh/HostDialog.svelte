<script lang="ts">
  import { untrack } from 'svelte'
  import { SSH_DEFAULT_KEY_PATH, SSH_MAX_PORT } from '../../lib/constants'
  import { pickFile } from '../../lib/ipc/dialog'
  import type { AuthMethod } from '../../lib/ipc/ssh'
  import type { AppError } from '../../lib/ipc/types'
  import { folders } from '../../lib/stores/folders.svelte'
  import { ssh, type HostForm } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import Segmented from '../../lib/ui/Segmented.svelte'
  import TextInput from '../../lib/ui/TextInput.svelte'

  // Screen 14.
  let { initial }: { initial: HostForm } = $props()

  const METHODS = [
    { value: 'agent', label: 'SSH agent' },
    { value: 'key', label: 'Key file' },
    { value: 'password', label: 'Password' },
  ] as const

  // A copy: nothing changes until it is saved.
  const start = untrack(() => initial)
  let name = $state(start.name)
  let host = $state(start.host)
  let port = $state(String(start.port))
  let user = $state(start.user)
  let method = $state<AuthMethod['kind']>(start.auth.kind)
  let keyPath = $state(start.auth.kind === 'key' ? start.auth.path : SSH_DEFAULT_KEY_PATH)
  let error = $state<string | null>(null)
  let saving = $state(false)

  async function browse() {
    try {
      const startIn = folders.home ? `${folders.home}/.ssh` : undefined
      const path = await pickFile('Choose a private key', startIn)
      if (path !== null) keyPath = folders.display(path)
    } catch (caught) {
      error = (caught as AppError).message
    }
  }

  async function save(connect: boolean) {
    if (saving) return
    const portNumber = Number(port.trim())
    if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > SSH_MAX_PORT) {
      error = `Port must be 1 to ${SSH_MAX_PORT}.`
      return
    }
    const auth: AuthMethod = method === 'key' ? { kind: 'key', path: keyPath } : { kind: method }
    saving = true
    error = null
    try {
      // Without a name, the address is a good one.
      const fields = { name: name.trim() || host.trim(), host, port: portNumber, user, auth }
      await ssh.save({ id: start.id, ...fields }, connect)
    } catch (caught) {
      error = (caught as AppError).message
    } finally {
      saving = false
    }
  }

  const submit = () => void save(true)
  const cancel = () => (ssh.form = null)
</script>

<Dialog title={start.id ? 'Edit SSH host' : 'Add SSH host'} oncancel={cancel}>
  <TextInput label="Name" bind:value={name} onenter={submit} />
  <div class="row">
    <div class="host"><TextInput label="Host" bind:value={host} onenter={submit} /></div>
    <div class="port"><TextInput label="Port" bind:value={port} onenter={submit} /></div>
  </div>
  <TextInput label="User" bind:value={user} onenter={submit} />
  <Segmented
    label="Log in with"
    options={METHODS}
    value={method}
    onchange={(value) => (method = value)}
  />
  {#if method === 'key'}
    <TextInput label="Key file" bind:value={keyPath} onenter={submit}>
      {#snippet after()}<Button onclick={() => void browse()}>Browse</Button>{/snippet}
    </TextInput>
  {/if}
  {#if error}<span class="error" role="alert">{error}</span>{/if}
  {#snippet actions()}
    <Button onclick={cancel}>Cancel</Button>
    <Button disabled={saving} onclick={() => void save(false)}>Save</Button>
    <Button variant="primary" disabled={saving} onclick={submit}>Save & connect</Button>
  {/snippet}
</Dialog>

<style>
  .row {
    display: flex;
    gap: var(--space-10);
  }
  .host {
    flex: 1;
  }
  .port {
    width: var(--port-input-width);
  }
  .error {
    color: var(--danger);
  }
</style>
