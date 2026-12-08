<script lang="ts" generics="T extends string | number">
  import Icon from '../icons/Icon.svelte'

  /** Pick one of many (ui-spec §5.14): the system's own list, styled like the mockup. */
  interface Props {
    label: string
    options: readonly { value: T; label: string }[]
    value: T
    onchange: (value: T) => void
  }

  let { label, options, value, onchange }: Props = $props()

  const selected = $derived(options.findIndex((option) => option.value === value))
</script>

<div class="select">
  <select
    aria-label={label}
    value={String(selected)}
    onchange={(event) => {
      const option = options[Number(event.currentTarget.value)]
      if (option) onchange(option.value)
    }}
  >
    {#each options as option, index (option.value)}
      <option value={String(index)}>{option.label}</option>
    {/each}
  </select>
  <span class="chevron" aria-hidden="true"><Icon name="chevron-down" size="var(--icon-xs)" /></span>
</div>

<style>
  .select {
    position: relative;
    flex-shrink: 0;
    display: flex;
  }
  select {
    appearance: none;
    height: var(--settings-control-height);
    padding: 0 calc(var(--space-10) + var(--icon-xs) + var(--space-10)) 0 var(--space-10);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    cursor: pointer;
  }
  select:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: var(--space-2);
  }
  option {
    background: var(--bg-menu);
    color: var(--text);
  }
  .chevron {
    position: absolute;
    top: 50%;
    right: var(--space-10);
    display: flex;
    color: var(--text-muted);
    transform: translateY(-50%);
    pointer-events: none;
  }
</style>
