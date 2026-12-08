<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    title: string
    /** Escape / Cancel. For blocking security dialogs this is "Close". */
    oncancel: () => void
    /** Danger border (e.g. identity changed, ui-spec §5.10). */
    danger?: boolean
    /** `alertdialog` for questions that need an answer. */
    alert?: boolean
    /** Focus the first button at the bottom, not the first one in the text. */
    focusActions?: boolean
    children: Snippet
    /** Buttons, right-aligned. */
    actions: Snippet
  }

  let {
    title,
    oncancel,
    danger = false,
    alert = false,
    focusActions = false,
    children,
    actions,
  }: Props = $props()
  let buttons = $state<HTMLElement>()

  const titleId = `dialog-title-${crypto.randomUUID()}`
  let box = $state<HTMLElement>()

  // Disabled controls can't take the focus (like `Menu.svelte`).
  const FOCUSABLE = [
    'button:not(:disabled)',
    '[href]',
    'input:not(:disabled)',
    'select:not(:disabled)',
    'textarea:not(:disabled)',
    '[tabindex]:not([tabindex="-1"])',
  ].join(', ')

  // Move focus into the dialog; give it back to whatever had it when closing.
  $effect(() => {
    const previous = document.activeElement as HTMLElement | null
    const first = (focusActions ? buttons : box)?.querySelector<HTMLElement>(FOCUSABLE)
    ;(first ?? box)?.focus()
    return () => previous?.focus()
  })

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      oncancel()
      return
    }
    if (event.key !== 'Tab' || !box) return
    // Keep Tab inside the dialog.
    const all = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)]
    const first = all[0]
    const last = all.at(-1)
    if (!first || !last) return
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault()
      last.focus()
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault()
      first.focus()
    }
  }
</script>

<div class="overlay">
  <div
    class="dialog"
    class:danger
    role={alert ? 'alertdialog' : 'dialog'}
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    bind:this={box}
    {onkeydown}
  >
    <h2 class="title" id={titleId}>{title}</h2>
    <div class="body">{@render children()}</div>
    <div class="actions" bind:this={buttons}>{@render actions()}</div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--overlay);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--space-14);
    min-width: var(--dialog-min-width);
    max-width: var(--dialog-max-width);
    padding: var(--space-22);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-panel);
  }
  .dialog:focus {
    outline: none;
  }
  .danger {
    border-color: var(--border-danger);
  }

  .title {
    margin: 0;
    font-size: var(--dialog-title-font-size);
    font-weight: var(--dialog-title-font-weight);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
    color: var(--text-muted);
    font-size: var(--ui-font-size);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-10);
    margin-top: var(--space-4);
  }
</style>
