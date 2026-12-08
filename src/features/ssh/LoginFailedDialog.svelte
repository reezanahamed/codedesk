<script lang="ts">
  import { ssh, type ConnectFailure } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import InfoBox from './InfoBox.svelte'

  // Screen 23; also for servers that can't be reached.
  let { failure }: { failure: ConnectFailure } = $props()

  const HINTS: Record<string, string> = {
    ssh_unreachable: 'Check the address and port, your network, and that the server is running.',
    ssh_agent: 'Add your key with ssh-add, or choose Key file or Password in Edit host.',
    ssh_file: 'Choose another key file in Edit host, or fix this file.',
    ssh_key_revoked: 'Ask the server admin. The connection was blocked.',
  }
  const LOGIN_CODES = ['ssh_login_failed', 'ssh_login_ended', 'ssh_agent', 'ssh_file']

  const { host, error } = $derived(failure)
  const isLogin = $derived(LOGIN_CODES.includes(error.code))
  const hint = $derived.by(() => {
    const known = HINTS[error.code]
    if (known) return known
    if (!isLogin) return null
    return host.auth.kind === 'password'
      ? 'Check the user name and the password.'
      : "Check the user name, or add your public key to the server's ~/.ssh/authorized_keys."
  })
  const close = () => (ssh.failure = null)
</script>

<Dialog
  alert
  title={isLogin ? `Couldn't log in to ${host.name}` : `Couldn't connect to ${host.name}`}
  oncancel={close}
>
  {#if error.code === 'ssh_login_failed' && host.auth.kind === 'key'}
    <span>The server didn't accept your key <code>{host.auth.path}</code>.</span>
  {/if}
  <InfoBox danger>{error.message}</InfoBox>
  {#if hint}<span>{hint}</span>{/if}
  {#snippet actions()}
    <Button onclick={close}>Close</Button>
    <Button onclick={() => ssh.editHost(host)}>Edit host</Button>
    <Button variant="primary" onclick={() => void ssh.tryAgain()}>Try again</Button>
  {/snippet}
</Dialog>

<style>
  code {
    color: var(--text);
    font-family: var(--font-mono);
  }
</style>
