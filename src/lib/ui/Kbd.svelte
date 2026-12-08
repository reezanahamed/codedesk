<script lang="ts">
  interface Props {
    /** Shortcut text, e.g. "Ctrl+Shift+T". */
    keys: string
  }

  let { keys }: Props = $props()
</script>

<kbd class="kbd">{keys}</kbd>

<style>
  .kbd {
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
  }
</style>
