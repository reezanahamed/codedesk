<script lang="ts">
  import type { Question, SshQuestion } from '../../lib/ipc/ssh'
  import { ssh } from '../../lib/stores/ssh.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Checkbox from '../../lib/ui/Checkbox.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import TextInput from '../../lib/ui/TextInput.svelte'

  // Screen 16: passphrase, password, or a question of the server itself.
  interface Props {
    asked: SshQuestion
    question: Extract<Question, { kind: 'passphrase' | 'password' | 'server' }>
  }

  let { asked, question }: Props = $props()
  let text = $state('')
  let remember = $state(true)

  const view = $derived.by(() => {
    switch (question.kind) {
      case 'passphrase':
        return { title: 'Passphrase for your key', about: question.path, label: 'Passphrase' }
      case 'password':
        return { title: `Password for ${asked.hostName}`, about: asked.address, label: 'Password' }
      case 'server':
        return { title: `${asked.hostName} asks`, about: asked.address, label: question.text }
    }
  })
  // One-time codes are never saved.
  const canRemember = $derived(question.kind !== 'server')

  function submit() {
    const answer = { kind: 'secret', text, remember: canRemember && remember } as const
    void ssh.answer(asked.questionId, answer)
  }
  const cancel = () => void ssh.answer(asked.questionId, { kind: 'no' })
</script>

<Dialog title={view.title} oncancel={cancel}>
  <code>{view.about}</code>
  {#if question.kind !== 'server' && question.again}
    <span class="error" role="alert">That was not right. Try again.</span>
  {/if}
  <TextInput
    label={view.label}
    type={question.kind === 'server' && question.echo ? 'text' : 'password'}
    bind:value={text}
    onenter={submit}
  />
  {#if canRemember}
    <Checkbox label="Remember in system keychain" bind:checked={remember} />
  {/if}
  <span class="note">Never saved in a file or log.</span>
  {#snippet actions()}
    <Button onclick={cancel}>Cancel</Button>
    <Button variant="primary" onclick={submit}>
      {question.kind === 'passphrase' ? 'Unlock & connect' : 'Connect'}
    </Button>
  {/snippet}
</Dialog>

<style>
  code {
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .error {
    color: var(--danger);
  }
  .note {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
