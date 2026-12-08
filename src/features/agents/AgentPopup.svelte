<script lang="ts">
  import { agents, needText } from '../../lib/stores/agents.svelte'
  import { tabs, type Tab } from '../../lib/stores/tabs.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'

  // ui-spec §5.6: an agent in another tab needs you.
  let { tab }: { tab: Tab } = $props()
</script>

<div class="popup" role="status">
  <button type="button" class="open" onclick={() => tabs.select(tab.id)}>
    <span class="title">
      <StatusDot tone="warning" size="md" />
      <span class="label">{agents.label(tab)} needs you</span>
    </span>
    <span class="question">{needText(tab.need)}</span>
    <span class="hint">Click to go to the tab →</span>
  </button>
  <div class="close">
    <IconButton
      icon="close"
      size="header"
      label="Close popup"
      tooltip="left"
      onclick={() => tabs.closePopup(tab.id)}
    />
  </div>
</div>

<style>
  .popup {
    position: relative;
    width: var(--popup-width);
    border: var(--border-width) solid var(--border-warning);
    border-radius: var(--radius-lg);
    background: var(--bg-warning);
  }
  .open {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    width: 100%;
    padding: var(--space-14) var(--space-16);
    border: 0;
    border-radius: inherit;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    /* Room for the close button. */
    padding-right: var(--control-md);
    font-weight: var(--font-weight-semibold);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .question {
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
  }
  .hint {
    color: var(--warning);
    font-size: var(--font-size-md);
  }
  .close {
    position: absolute;
    top: var(--space-8);
    right: var(--space-8);
  }
</style>
