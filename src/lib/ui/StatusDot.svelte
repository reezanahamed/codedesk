<script lang="ts">
  import type { DotSize, DotTone } from './types'

  interface Props {
    tone: DotTone
    size?: DotSize
    /** Screen-reader text when no visible word is next to the dot. */
    label?: string
  }

  let { tone, size = 'sm', label }: Props = $props()
</script>

<span class="dot {tone} {size}" aria-hidden={label ? undefined : 'true'}></span>
{#if label}<span class="visually-hidden">{label}</span>{/if}

<style>
  .dot {
    display: inline-block;
    flex-shrink: 0;
    border-radius: var(--radius-round);
  }

  .sm {
    width: var(--dot-size);
    height: var(--dot-size);
  }
  .md {
    width: var(--dot-size-md);
    height: var(--dot-size-md);
  }
  .lg {
    width: var(--dot-size-lg);
    height: var(--dot-size-lg);
  }
  .xl {
    width: var(--dot-size-xl);
    height: var(--dot-size-xl);
  }

  .accent {
    background: var(--accent);
  }
  .warning {
    background: var(--warning);
  }
  .muted {
    background: var(--text-muted);
  }
  .danger {
    background: var(--danger);
  }
  .success {
    background: var(--success);
  }
  .off {
    background: var(--dot-off);
  }
</style>
