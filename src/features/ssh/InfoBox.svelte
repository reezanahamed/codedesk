<script lang="ts">
  import type { Snippet } from 'svelte'

  /** Framed mono text in a dialog: fingerprints, the server's error. */
  let { danger = false, children }: { danger?: boolean; children: Snippet } = $props()
</script>

<div class="box" class:danger>{@render children()}</div>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    padding: var(--space-12);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .danger {
    color: var(--danger);
  }
  .box :global(.label) {
    color: var(--text-dim);
  }
  .box :global(.changed) {
    color: var(--danger);
  }
</style>
