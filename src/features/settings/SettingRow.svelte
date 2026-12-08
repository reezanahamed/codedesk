<script lang="ts">
  import type { Snippet } from 'svelte'

  /** One row of the Settings page: label + hint on the left, the control on the right. */
  interface Props {
    label: string
    hint: string
    children: Snippet
  }

  let { label, hint, children }: Props = $props()
</script>

<div class="row">
  <div class="text">
    <span class="label">{label}</span>
    <span class="hint">{hint}</span>
  </div>
  {@render children()}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-16);
    padding: var(--space-14) 0;
    border-bottom: var(--border-width) solid var(--border);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .label {
    font-size: var(--settings-label-font-size);
  }
  .hint {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
