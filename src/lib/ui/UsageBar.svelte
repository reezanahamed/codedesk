<script lang="ts">
  import { clamp } from '../utils/math'
  import { usageLevel } from './usage-level'

  const PERCENT_MAX = 100

  interface Props {
    /** Window name, e.g. "5h" or "week". */
    label: string
    /** null = not known. */
    percent: number | null
    /** e.g. "resets in 1h 20m". */
    note: string
    /** Who the usage belongs to, for the accessible name ("claude"). */
    owner: string
  }

  let { label, percent, note, owner }: Props = $props()
  const shown = $derived(clamp(Math.round(percent ?? 0), 0, PERCENT_MAX))
  const level = $derived(usageLevel(shown))
</script>

<div class="usage level-{level}">
  <div class="row">
    <span class="label">{label}</span>
    <span
      class="track"
      role="meter"
      aria-label="{owner} {label} usage"
      aria-valuenow={shown}
      aria-valuemin={0}
      aria-valuemax={PERCENT_MAX}
      aria-valuetext={percent === null ? 'not known' : undefined}
    >
      <span class="fill" style:width="{shown}%"></span>
    </span>
    <span class="percent" class:unknown={percent === null}>
      {percent === null ? '–' : `${shown}%`}
    </span>
  </div>
  {#if note}<div class="note">{note}</div>{/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    font-size: var(--font-size-sm);
  }
  .label {
    width: var(--usage-label-width);
    color: var(--text-muted);
  }
  .track {
    flex: 1;
    display: flex;
    height: var(--usage-bar-height);
    border-radius: calc(var(--usage-bar-height) / 2);
    background: var(--bg-selected);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--bar-color);
  }
  .percent {
    width: var(--usage-label-width);
    text-align: right;
    color: var(--bar-color);
  }
  .percent.unknown {
    color: var(--text-dim);
  }
  .note {
    padding-left: calc(var(--usage-label-width) + var(--space-8));
    color: var(--text-dim);
    font-size: var(--font-size-2xs);
  }

  .level-normal {
    --bar-color: var(--accent);
  }
  .level-warning {
    --bar-color: var(--warning);
  }
  .level-danger {
    --bar-color: var(--danger);
  }
</style>
