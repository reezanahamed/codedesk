<script lang="ts">
  import type { SshQuestion } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import InfoBox from './InfoBox.svelte'

  // Screen 17.
  let { asked, bytes }: { asked: SshQuestion; bytes: number } = $props()

  const BYTES_PER_MB = 1_000_000
  const size = $derived((bytes / BYTES_PER_MB).toFixed(1))
  const answer = (kind: 'yes' | 'no') => void ssh.answer(asked.questionId, { kind })
</script>

<Dialog title="Keep your terminals alive on {asked.hostName}?" oncancel={() => answer('no')}>
  <span>
    CodeDesk can install a small helper ({size} MB) in <code>~/.aterm</code> on this server. If the connection
    drops, your terminals and agents keep running.
  </span>
  <InfoBox>
    <span>
      <span class="check">✓</span> Copied over this SSH connection — nothing is downloaded on the server
    </span>
    <span><span class="check">✓</span> Open source, checked before it runs</span>
    <span>
      <span class="check">✓</span> Remove any time, when no terminal runs there: rm -rf ~/.aterm
    </span>
  </InfoBox>
  <span class="note">
    Not now: the tab still works, but programs stop if the connection drops.
  </span>
  {#snippet actions()}
    <Button onclick={() => answer('no')}>Not now</Button>
    <Button variant="primary" onclick={() => answer('yes')}>Install</Button>
  {/snippet}
</Dialog>

<style>
  code {
    color: var(--text);
    font-family: var(--font-mono);
  }
  .check {
    color: var(--success);
  }
  .note {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
