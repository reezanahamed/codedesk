<script lang="ts">
  import Icon from '../icons/Icon.svelte'
  import type { IconName } from '../icons/icons'
  import Tooltip from './Tooltip.svelte'
  import type { IconButtonSize, TooltipAlign, TooltipPlacement } from './types'

  interface Props {
    /** Accessible name and tooltip text (required: ui-spec §7). */
    label: string
    icon: IconName
    shortcut?: string
    size?: IconButtonSize
    /** Selected look (activity bar). Sets `aria-pressed`. */
    active?: boolean
    tooltip?: TooltipPlacement
    tooltipAlign?: TooltipAlign
    onclick?: (event: MouseEvent) => void
    /** For menus: `aria-expanded` + `aria-haspopup`. */
    expanded?: boolean
    element?: HTMLButtonElement
  }

  let {
    label,
    icon,
    shortcut,
    size = 'panel',
    active,
    tooltip = 'bottom',
    tooltipAlign = 'center',
    onclick,
    expanded,
    element = $bindable(),
  }: Props = $props()

  const ICON_SIZES: Record<IconButtonSize, string> = {
    activity: 'var(--icon-xl)',
    window: 'var(--icon-xs)',
    panel: 'var(--icon-sm)',
    header: 'var(--icon-xs)',
    tab: 'var(--icon-sm)',
  }
</script>

<Tooltip text={label} {shortcut} placement={tooltip} align={tooltipAlign}>
  <button
    bind:this={element}
    type="button"
    class="icon-button {size}"
    class:active
    aria-label={label}
    aria-pressed={active}
    aria-expanded={expanded}
    aria-haspopup={expanded === undefined ? undefined : 'menu'}
    {onclick}
  >
    <Icon name={icon} size={ICON_SIZES[size]} />
  </button>
</Tooltip>

<style>
  .icon-button {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background var(--dur-fast),
      color var(--dur-fast);
  }

  .icon-button:hover,
  .icon-button[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--text);
  }

  .activity {
    width: var(--control-xl);
    height: var(--control-xl);
    border-radius: var(--radius-lg);
  }
  .window {
    width: var(--window-button-width);
    height: var(--control-md);
  }
  .panel {
    width: var(--control-sm);
    height: var(--control-sm);
  }
  .header {
    width: var(--control-md);
    height: var(--control-md);
    border-radius: var(--radius-md);
  }
  .tab {
    width: var(--tab-new-width);
    height: 100%;
    border-radius: 0;
  }

  .active,
  .active:hover {
    background: var(--bg-raised);
    color: var(--accent);
  }
</style>
