<script lang="ts">
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import HelperInstallDialog from './HelperInstallDialog.svelte'
  import HostDialog from './HostDialog.svelte'
  import HostKeyDialog from './HostKeyDialog.svelte'
  import IdentityChangedDialog from './IdentityChangedDialog.svelte'
  import LoginFailedDialog from './LoginFailedDialog.svelte'
  import SecretPrompt from './SecretPrompt.svelte'
  import ServerFolderDialog from './ServerFolderDialog.svelte'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import StillRunningDialog from './StillRunningDialog.svelte'

  // One at a time; a question of a running connection comes first.
  const asked = $derived(ssh.question)
</script>

<!-- Stays open under a question of another connection: the typed text is kept. -->
{#if ssh.form}
  <HostDialog initial={ssh.form} />
{/if}
{#if asked}
  <!-- A new question never keeps the text typed for the last one. -->
  {#key asked.questionId}
    {#if asked.question.kind === 'trustHost'}
      <HostKeyDialog {asked} serverKey={asked.question.key} />
    {:else if asked.question.kind === 'identityChanged'}
      <IdentityChangedDialog {asked} saved={asked.question.saved} now={asked.question.now} />
    {:else if asked.question.kind === 'installHelper'}
      <HelperInstallDialog {asked} bytes={asked.question.bytes} />
    {:else}
      <SecretPrompt {asked} question={asked.question} />
    {/if}
  {/key}
{:else if serverFolders.picking}
  <ServerFolderDialog pick={serverFolders.picking} />
{:else if ssh.form}
  <!-- Shown above. -->
{:else if ssh.failure}
  <LoginFailedDialog failure={ssh.failure} />
{:else if ssh.stillRunning}
  <StillRunningDialog found={ssh.stillRunning} />
{:else if ssh.removing}
  <Dialog title="Remove {ssh.removing.name}?" alert oncancel={() => (ssh.removing = null)}>
    <span>
      The server is removed from this list, its connection ends and its saved password is forgotten.
      Nothing changes on the server.
    </span>
    {#snippet actions()}
      <Button onclick={() => (ssh.removing = null)}>Cancel</Button>
      <Button variant="danger" onclick={() => void ssh.confirmRemove()}>Remove</Button>
    {/snippet}
  </Dialog>
{/if}
