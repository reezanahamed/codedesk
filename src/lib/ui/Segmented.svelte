<script lang="ts" generics="T extends string">
  /** One choice out of a few, side by side (radio buttons underneath). */
  interface Props {
    label: string
    options: readonly { value: T; label: string }[]
    value: T
    onchange: (value: T) => void
    /** In a settings row: the row shows the label, the options keep their own width. */
    inline?: boolean
  }

  let { label, options, value, onchange, inline = false }: Props = $props()

  const name = `segmented-${crypto.randomUUID()}`
</script>

<fieldset class:inline>
  <legend class:visually-hidden={inline}>{label}</legend>
  <div class="options">
    {#each options as option (option.value)}
      <label class:selected={option.value === value}>
        <input
          class="visually-hidden"
          type="radio"
          {name}
          value={option.value}
          checked={option.value === value}
          onchange={() => onchange(option.value)}
        />
        {option.label}
      </label>
    {/each}
  </div>
</fieldset>

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  legend {
    margin-bottom: var(--space-4);
    padding: 0;
  }
  .options {
    display: flex;
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  label {
    position: relative;
    flex: 1;
    padding: var(--space-6) 0;
    text-align: center;
    cursor: pointer;
  }
  .selected {
    background: var(--bg-selected);
    color: var(--text);
  }
  .inline label {
    flex: none;
    padding: var(--space-6) var(--space-12);
    font-size: var(--font-size-code);
  }
  .inline {
    flex-shrink: 0;
  }
  label:focus-within {
    box-shadow: inset 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
</style>
