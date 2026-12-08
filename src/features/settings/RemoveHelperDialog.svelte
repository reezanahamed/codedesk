<script lang="ts">
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'

  /** Asks before the helper (and every program it keeps) goes away. */
  interface Props {
    name: string
    busy: boolean
    onconfirm: () => void
    oncancel: () => void
  }

  let { name, busy, onconfirm, oncancel }: Props = $props()
</script>

<Dialog title="Remove the helper from {name}?" alert {oncancel}>
  <p class="text">
    Programs it keeps running on {name} end now, also the terminals open here. New terminals on
    {name} then end when the connection drops.
  </p>
  {#snippet actions()}
    <Button onclick={oncancel}>Cancel</Button>
    <Button variant="danger" disabled={busy} onclick={onconfirm}>Remove</Button>
  {/snippet}
</Dialog>

<style>
  .text {
    margin: 0;
    color: var(--text-muted);
  }
</style>
