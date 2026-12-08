<script lang="ts">
  import { usage } from '../../lib/stores/usage.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'

  // Screen 5.
  const POINTS = [
    'Your current status line keeps working',
    'Saves only usage limits, model, effort and context size',
    'Never saves your code or chats',
    'Limits need a Pro, Max or Ultra plan',
  ]
</script>

<Dialog title="Show Claude's limits, model and context?" oncancel={() => usage.cancel()}>
  <p class="text">
    To read them, CodeDesk adds a small helper to Claude Code's status line setting in
    <code>~/.claude/settings.json</code>.
  </p>
  <ul class="points">
    {#each POINTS as point (point)}
      <li><span class="check" aria-hidden="true">✓</span> {point}</li>
    {/each}
  </ul>
  <p class="undo">Undo any time in Settings → Agents.</p>
  {#snippet actions()}
    <Button onclick={() => usage.cancel()}>Not now</Button>
    <Button variant="primary" disabled={usage.busy} onclick={() => usage.connect()}>Connect</Button>
  {/snippet}
</Dialog>

<style>
  .text,
  .undo {
    margin: 0;
  }
  code {
    color: var(--text);
    font-family: var(--font-mono);
  }
  .points {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    margin: 0;
    padding: var(--space-12);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-size: var(--font-size-code);
    list-style: none;
  }
  .check {
    color: var(--success);
  }
  .undo {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
