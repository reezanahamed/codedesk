<script lang="ts">
  import type { Snippet } from 'svelte'

  import type { ButtonSize, ButtonVariant } from './types'

  interface Props {
    variant?: ButtonVariant
    size?: ButtonSize
    type?: 'button' | 'submit'
    disabled?: boolean
    onclick?: (event: MouseEvent) => void
    children: Snippet
  }

  let {
    variant = 'secondary',
    size = 'md',
    type = 'button',
    disabled = false,
    onclick,
    children,
  }: Props = $props()
</script>

<button {type} class="button {variant} {size}" {disabled} {onclick}>
  {@render children()}
</button>

<style>
  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-6);
    padding: 0 var(--space-14);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font-family: var(--font-ui);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--dur-fast),
      border-color var(--dur-fast);
  }

  .md {
    height: var(--button-height-md);
    font-size: var(--font-size-code);
  }
  .sm {
    height: var(--button-height-sm);
    padding: 0 var(--space-12);
    font-size: var(--font-size-md);
  }

  .secondary:hover {
    background: var(--bg-hover);
  }

  /* "Show viewer": quieter border, muted text (mockup). */
  .subtle {
    border-color: var(--border);
    color: var(--text-muted);
  }
  .subtle:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .primary,
  .danger {
    border-color: transparent;
    color: var(--text-on-accent);
    font-weight: var(--font-weight-semibold);
  }
  .primary {
    background: var(--accent);
  }
  .primary:hover {
    background: var(--accent-hover);
  }
  .danger {
    background: var(--danger);
  }

  .button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
