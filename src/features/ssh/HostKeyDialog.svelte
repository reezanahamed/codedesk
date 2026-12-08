<script lang="ts">
  import type { ServerKey, SshQuestion } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import InfoBox from './InfoBox.svelte'

  // Screen 15. Cancel has the focus first.
  let { asked, serverKey }: { asked: SshQuestion; serverKey: ServerKey } = $props()

  const answer = (kind: 'yes' | 'no') => void ssh.answer(asked.questionId, { kind })
</script>

<Dialog title="First time connecting to {asked.hostName}" oncancel={() => answer('no')}>
  <span>
    Check that this is the right server. Ask the server admin, or compare with your hosting
    dashboard.
  </span>
  <InfoBox>
    <span class="label">Server fingerprint ({serverKey.algorithm})</span>
    <span>{serverKey.fingerprint}</span>
  </InfoBox>
  <span>If you trust it, it's saved in ~/.ssh/known_hosts and you won't be asked again.</span>
  {#snippet actions()}
    <Button onclick={() => answer('no')}>Cancel</Button>
    <Button variant="primary" onclick={() => answer('yes')}>Trust & connect</Button>
  {/snippet}
</Dialog>
