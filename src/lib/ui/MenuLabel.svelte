<script lang="ts">
  interface Props {
    text: string
  }

  let { text }: Props = $props()
</script>

<span class="label">{text}</span>

<style>
  .label {
    padding: var(--space-2) var(--space-10) var(--space-4);
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
</style>
