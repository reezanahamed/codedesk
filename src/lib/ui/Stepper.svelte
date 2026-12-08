<script lang="ts">
  /** A number with − / + (ui-spec §5.14). Arrow keys work on the value, too. */
  interface Props {
    label: string
    value: number
    min: number
    max: number
    step?: number
    onchange: (value: number) => void
  }

  let { label, value, min, max, step = 1, onchange }: Props = $props()

  function change(by: number) {
    const next = Math.min(max, Math.max(min, value + by))
    if (next !== value) onchange(next)
  }

  function onkeydown(event: KeyboardEvent) {
    const by: Record<string, number> = {
      ArrowUp: step,
      ArrowRight: step,
      ArrowDown: -step,
      ArrowLeft: -step,
    }
    const delta = by[event.key]
    if (delta === undefined) return
    event.preventDefault()
    change(delta)
  }
</script>

<div class="stepper">
  <button type="button" aria-label="Smaller" disabled={value <= min} onclick={() => change(-step)}>
    −
  </button>
  <span
    class="value"
    role="spinbutton"
    tabindex="0"
    aria-label={label}
    aria-valuenow={value}
    aria-valuemin={min}
    aria-valuemax={max}
    {onkeydown}
  >
    {value}
  </span>
  <button type="button" aria-label="Bigger" disabled={value >= max} onclick={() => change(step)}>
    +
  </button>
</div>

<style>
  .stepper {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    height: var(--settings-control-height);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
  }
  button {
    width: var(--stepper-button-width);
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    cursor: pointer;
  }
  button:disabled {
    color: var(--text-dim);
    cursor: default;
  }
  button:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .value {
    width: var(--stepper-value-width);
    text-align: center;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  button:focus-visible,
  .value:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--focus-ring-width));
  }
</style>
