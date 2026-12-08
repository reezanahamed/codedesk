<script lang="ts">
  /** Inline text box for renaming a tab. Enter / leaving = save, Escape = cancel. */
  interface Props {
    value: string
    /** Accessible name, e.g. "Rename tab". */
    label: string
    oncommit: (value: string) => void
    oncancel: () => void
  }

  let { value, label, oncommit, oncancel }: Props = $props()

  let input = $state<HTMLInputElement>()
  let done = false

  $effect(() => {
    input?.focus()
    input?.select()
  })

  function finish(save: boolean) {
    if (done) return
    done = true
    if (save) oncommit(input?.value ?? value)
    else oncancel()
  }

  function onkeydown(event: KeyboardEvent) {
    // Keys belong to the text box, not to the tab list (arrows switch tabs there).
    event.stopPropagation()
    if (event.key === 'Enter') finish(true)
    else if (event.key === 'Escape') finish(false)
  }
</script>

<input
  bind:this={input}
  class="rename"
  type="text"
  aria-label={label}
  {value}
  size={Math.max(value.length, 8)}
  spellcheck="false"
  {onkeydown}
  onblur={() => finish(true)}
  onclick={(event) => event.stopPropagation()}
  ondblclick={(event) => event.stopPropagation()}
/>

<style>
  .rename {
    min-width: 0;
    padding: 0 var(--space-4);
    border: var(--border-width) solid var(--accent);
    border-radius: var(--radius-sm);
    outline: none;
    background: var(--bg-base);
    color: var(--text);
    font: inherit;
  }
</style>
