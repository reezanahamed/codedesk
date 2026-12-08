<script lang="ts" generics="T extends string">
  /** Color circles, one picked (ui-spec §5.14). Radio buttons underneath. */
  interface Props {
    label: string
    /** `color` is a CSS color, e.g. `var(--accent-blue)`. */
    options: readonly { value: T; label: string; color: string }[]
    value: T
    onchange: (value: T) => void
  }

  let { label, options, value, onchange }: Props = $props()

  const name = `swatches-${crypto.randomUUID()}`
</script>

<div class="swatches" role="radiogroup" aria-label={label}>
  {#each options as option (option.value)}
    <label
      class:selected={option.value === value}
      title={option.label}
      style:--swatch={option.color}
    >
      <input
        class="visually-hidden"
        type="radio"
        {name}
        value={option.value}
        aria-label={option.label}
        checked={option.value === value}
        onchange={() => onchange(option.value)}
      />
    </label>
  {/each}
</div>

<style>
  .swatches {
    display: flex;
    gap: var(--space-10);
  }
  label {
    width: var(--swatch-size);
    height: var(--swatch-size);
    border: var(--focus-ring-width) solid transparent;
    border-radius: var(--radius-round);
    background: var(--swatch);
    cursor: pointer;
  }
  .selected {
    border-color: var(--text);
  }
  label:focus-within {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: var(--space-2);
  }
</style>
