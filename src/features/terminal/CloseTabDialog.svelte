<script lang="ts">
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'

  /**
   * Close-tab warning (workflow 02 step 8, ui-spec §5.1): a program other than
   * the shell still runs. Cancel has focus first, so a stray Enter keeps it.
   */
  interface Props {
    /** The running program, e.g. `claude`. */
    program: string
    onconfirm: () => void
    oncancel: () => void
  }

  let { program, onconfirm, oncancel }: Props = $props()
</script>

<Dialog title="Close this tab?" {oncancel} alert>
  <p class="text">
    <code>{program}</code> is still running in this tab. Closing the tab stops it.
  </p>
  {#snippet actions()}
    <Button onclick={oncancel}>Cancel</Button>
    <Button variant="danger" onclick={onconfirm}>Close tab</Button>
  {/snippet}
</Dialog>

<style>
  .text {
    margin: 0;
  }
  code {
    color: var(--text);
    font-family: var(--font-mono);
  }
</style>
