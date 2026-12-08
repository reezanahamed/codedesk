<script lang="ts">
  /** On / off (ui-spec §5.14). The label is for screen readers; the row shows it. */
  interface Props {
    label: string
    checked: boolean
    onchange: (checked: boolean) => void
  }

  let { label, checked, onchange }: Props = $props()
</script>

<button
  type="button"
  class="switch"
  class:on={checked}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  .switch {
    --knob-gap: calc((var(--switch-height) - var(--switch-knob-size)) / 2);
    position: relative;
    flex-shrink: 0;
    width: var(--switch-width);
    height: var(--switch-height);
    padding: 0;
    border: 0;
    border-radius: calc(var(--switch-height) / 2);
    background: var(--border-strong);
    cursor: pointer;
    transition: background var(--dur-fast);
  }
  .switch.on {
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: var(--knob-gap);
    left: var(--knob-gap);
    width: var(--switch-knob-size);
    height: var(--switch-knob-size);
    border-radius: var(--radius-round);
    background: var(--text);
    transition: left var(--dur-fast);
  }
  .on .knob {
    left: calc(var(--switch-width) - var(--switch-knob-size) - var(--knob-gap));
  }
  .switch:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: var(--space-2);
  }
</style>
