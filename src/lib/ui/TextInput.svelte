<script lang="ts">
  import type { Snippet } from 'svelte'

  /** Text field with its label above (ui-spec §5.14). */
  interface Props {
    label: string
    value: string
    type?: 'text' | 'password'
    placeholder?: string
    /** Enter was pressed. */
    onenter?: () => void
    /** Next to the field, e.g. a Browse button. */
    after?: Snippet
  }

  let { label, value = $bindable(), type = 'text', placeholder, onenter, after }: Props = $props()

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || !onenter) return
    event.preventDefault()
    onenter()
  }
</script>

<div class="field">
  <label>
    <span>{label}</span>
    <input
      {type}
      bind:value
      {placeholder}
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
      {onkeydown}
    />
  </label>
  {@render after?.()}
</div>

<style>
  .field {
    display: flex;
    align-items: flex-end;
    gap: var(--space-8);
  }
  label {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  input {
    box-sizing: border-box;
    width: 100%;
    height: var(--control-lg);
    padding: 0 var(--space-10);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--bg-base);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  input:focus {
    border-color: var(--accent);
    outline: none;
  }
</style>
