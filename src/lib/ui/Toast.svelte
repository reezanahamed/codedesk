<script lang="ts">
  import Icon from '../icons/Icon.svelte'
  import type { IconName } from '../icons/icons'
  import type { ToastAction, ToastKind } from '../stores/toasts.svelte'
  import Button from './Button.svelte'

  interface Props {
    kind: ToastKind
    title: string
    detail?: string
    actions?: ToastAction[]
  }

  let { kind, title, detail, actions = [] }: Props = $props()

  const ICONS: Record<ToastKind, IconName> = { info: 'info', error: 'error', update: 'download' }
</script>

<div class="toast {kind}" role={kind === 'error' ? 'alert' : 'status'}>
  <span class="title">
    <span class="icon"><Icon name={ICONS[kind]} size="var(--icon-sm)" /></span>
    {title}
  </span>
  {#if detail}<span class="detail">{detail}</span>{/if}
  {#if actions.length > 0}
    <div class="actions">
      {#each actions as action (action.label)}
        <Button size="sm" variant={action.primary ? 'primary' : 'secondary'} onclick={action.run}>
          {action.label}
        </Button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .toast {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    width: var(--popup-width);
    padding: var(--space-14) var(--space-16);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-menu);
    color: var(--text);
  }
  .error {
    border-color: var(--border-danger);
    background: var(--bg-danger);
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    font-weight: var(--font-weight-semibold);
  }
  .icon {
    color: var(--accent);
  }
  .info .icon {
    color: var(--text-muted);
  }
  .error .title,
  .error .icon {
    color: var(--danger);
  }

  .detail {
    color: var(--text-muted);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
  }
  .error .detail {
    font-family: var(--font-mono);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-8);
    margin-top: var(--space-2);
  }
</style>
