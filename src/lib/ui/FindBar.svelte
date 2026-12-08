<script lang="ts">
  import IconButton from './IconButton.svelte'
  import type { FindDirection, FindResults } from './types'

  /**
   * Find in the terminal (Ctrl+Shift+F) or viewer (Ctrl+F). No mockup exists;
   * built from tokens and shared primitives (decision #83). Enter = next match,
   * Shift+Enter = previous, Escape = close.
   */
  interface Props {
    /** Accessible name, e.g. "Find in terminal". */
    label: string
    results: FindResults | null
    /** `typing` = the text changed: keep or extend the current match. */
    onfind: (term: string, direction: FindDirection) => void
    onclose: () => void
  }

  let { label, results, onfind, onclose }: Props = $props()

  let term = $state('')
  let input = $state<HTMLInputElement>()

  const summary = $derived.by(() => {
    if (!term || !results) return ''
    if (results.count === 0) return 'No results'
    if (results.index < 0) return `${results.count}+ results`
    return `${results.index + 1} of ${results.count}`
  })

  /** Focus and select the text (the shortcut pressed again while open). */
  export function focus(): void {
    input?.focus()
    input?.select()
  }

  $effect(() => {
    focus()
  })

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault()
      if (term) onfind(term, event.shiftKey ? 'previous' : 'next')
    } else if (event.key === 'Escape') {
      event.preventDefault()
      onclose()
    }
  }
</script>

<div class="find-bar" role="search">
  <input
    bind:this={input}
    bind:value={term}
    class="input"
    type="text"
    placeholder="Find"
    aria-label={label}
    spellcheck="false"
    autocomplete="off"
    oninput={() => onfind(term, 'typing')}
    {onkeydown}
  />
  <span class="summary" aria-live="polite">{summary}</span>
  <IconButton
    label="Previous match"
    shortcut="Shift+Enter"
    icon="chevron-up"
    onclick={() => term && onfind(term, 'previous')}
  />
  <IconButton
    label="Next match"
    shortcut="Enter"
    icon="chevron-down"
    onclick={() => term && onfind(term, 'next')}
  />
  <IconButton label="Close find" shortcut="Escape" icon="close" onclick={onclose} />
</div>

<style>
  .find-bar {
    position: absolute;
    top: var(--space-8);
    right: var(--space-22);
    z-index: var(--z-menu);
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-4) var(--space-6);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-menu);
  }

  .input {
    width: var(--find-input-width);
    height: var(--button-height-sm);
    padding: 0 var(--space-8);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
  }
  .input:focus {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--border-width));
  }

  .summary {
    min-width: var(--usage-label-width);
    color: var(--text-dim);
    font-size: var(--font-size-xs);
    text-align: center;
    white-space: nowrap;
  }
</style>
