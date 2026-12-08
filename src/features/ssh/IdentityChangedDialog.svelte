<script lang="ts">
  import type { ServerKey, SshQuestion } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import InfoBox from './InfoBox.svelte'

  // Screen 22: blocked. Replacing the key needs a second confirmation.
  interface Props {
    asked: SshQuestion
    saved: ServerKey[]
    now: ServerKey
  }

  let { asked, saved, now }: Props = $props()
  let confirming = $state(false)

  const answer = (kind: 'yes' | 'no') => void ssh.answer(asked.questionId, { kind })
</script>

{#snippet keys()}
  <InfoBox>
    <!-- By position: a key twice must never keep this warning from showing. -->
    {#each saved as key, index (index)}
      <span><span class="label">Saved:</span> {key.fingerprint}</span>
    {/each}
    <span><span class="label">Now:</span> <span class="changed">{now.fingerprint}</span></span>
  </InfoBox>
{/snippet}

{#if !confirming}
  <Dialog
    danger
    alert
    title="Warning: {asked.hostName}'s identity has changed"
    oncancel={() => answer('no')}
  >
    <span>
      The server's fingerprint is different from last time. Someone may be trying to listen to your
      connection. It can also happen if the server was reinstalled.
    </span>
    {@render keys()}
    <span class="strong">The connection was blocked to keep you safe.</span>
    {#snippet actions()}
      <!-- First in the page, so it has the focus; the link is drawn on the left. -->
      <Button onclick={() => answer('no')}>Close</Button>
      <button type="button" class="link" onclick={() => (confirming = true)}>
        Server was reinstalled? Update the key…
      </button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog danger alert title="Trust the new key of {asked.hostName}?" oncancel={() => answer('no')}>
    <span>
      Only do this if you know the server was reinstalled or its key was changed, and the new
      fingerprint is right. The saved key in ~/.ssh/known_hosts is replaced.
    </span>
    {@render keys()}
    {#snippet actions()}
      <Button onclick={() => answer('no')}>Cancel</Button>
      <Button variant="danger" onclick={() => answer('yes')}>Replace key & connect</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .strong {
    color: var(--text);
  }
  .link {
    order: -1;
    margin-right: auto;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-size: var(--font-size-md);
    text-decoration: underline;
    cursor: pointer;
  }
</style>
