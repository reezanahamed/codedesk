<script lang="ts">
  import Button from '../../lib/ui/Button.svelte'
  import Dialog from '../../lib/ui/Dialog.svelte'
  import { formatCount } from '../../lib/utils/format'
  import { countPasteLines, pastePreview } from './paste'

  /**
   * ui-spec §5.15: shown only for multi-line paste at a plain shell prompt.
   * Cancel has focus first, so a stray Enter doesn't run the commands.
   */
  interface Props {
    text: string
    onpaste: () => void
    oncancel: () => void
  }

  let { text, onpaste, oncancel }: Props = $props()

  const lineCount = $derived(countPasteLines(text))
  const preview = $derived(pastePreview(text))
</script>

<Dialog title="Paste {lineCount} lines?" {oncancel} alert>
  <p class="text">At a shell prompt, each line runs as a command right away.</p>
  <pre class="preview">{preview.lines.join('\n')}</pre>
  {#if preview.hidden > 0}
    <p class="more">…and {formatCount(preview.hidden, 'more line', 'more lines')}</p>
  {/if}
  {#snippet actions()}
    <Button onclick={oncancel}>Cancel</Button>
    <Button variant="primary" onclick={onpaste}>Paste</Button>
  {/snippet}
</Dialog>

<style>
  .text,
  .more {
    margin: 0;
  }
  .more {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
  .preview {
    max-width: var(--dialog-max-width);
    margin: 0;
    padding: var(--space-10) var(--space-12);
    overflow: hidden;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    white-space: pre;
    text-overflow: ellipsis;
  }
</style>
