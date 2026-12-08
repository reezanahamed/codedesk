<script lang="ts">
  import type { Snippet } from 'svelte'
  import { copyText } from '../../lib/ipc/clipboard'
  import type { AppError } from '../../lib/ipc/types'
  import { toasts, toastDetails, type ToastItem } from '../../lib/stores/toasts.svelte'
  import Toast from '../../lib/ui/Toast.svelte'

  /** `children`: more popups in the same corner, below the toasts. */
  let { children }: { children?: Snippet } = $props()

  /** Errors always get Copy details + Dismiss (ui-spec §5.6b). */
  function actionsFor(toast: ToastItem) {
    if (toast.kind !== 'error') return toast.actions
    return [
      ...toast.actions,
      {
        label: 'Copy details',
        run: () => {
          copyText(toastDetails(toast)).catch((error: AppError) =>
            toasts.error("Couldn't copy the details", error),
          )
        },
      },
      { label: 'Dismiss', run: () => toasts.dismiss(toast.id) },
    ]
  }
</script>

<div class="host" aria-live="polite">
  {#each toasts.items as toast (toast.id)}
    <Toast
      kind={toast.kind}
      title={toast.title}
      detail={toast.detail}
      actions={actionsFor(toast)}
    />
  {/each}
  {@render children?.()}
</div>

<style>
  /* Bottom-right, above the status bar (same place as the agent popup). */
  .host {
    position: fixed;
    right: var(--popup-offset-right);
    bottom: var(--popup-offset-bottom);
    z-index: var(--z-popup);
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
  }
</style>
