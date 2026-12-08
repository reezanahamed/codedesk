<script lang="ts">
  import { sessionInfo } from '../../lib/stores/session-info.svelte'
  import { CLAUDE_AGENT, usage } from '../../lib/stores/usage.svelte'
  import { usageColor } from '../../lib/ui/usage-level'
  import SessionPopup from './SessionPopup.svelte'
  import { sessionText } from './session-text'

  // Model · effort · context of the selected tab's agent (ui-spec §5.9).
  let button = $state<HTMLButtonElement>()
  const info = $derived(sessionInfo.active)
  const needsPermission = $derived(info?.agent === CLAUDE_AGENT && !usage.claude?.sessionInfo)
  const percent = $derived(info?.usedPercent == null ? null : Math.round(info.usedPercent))

  function toggle() {
    if (sessionInfo.popupOpen) sessionInfo.close()
    else sessionInfo.open()
  }
</script>

{#if info && needsPermission}
  <!-- Until the limits are loaded it isn't known whether claude is connected. -->
  {#if usage.claude}
    <button type="button" class="item" onclick={() => usage.ask()}>claude · Connect…</button>
  {/if}
{:else if info}
  <button
    bind:this={button}
    type="button"
    class="item"
    class:open={sessionInfo.popupOpen}
    aria-haspopup="dialog"
    aria-expanded={sessionInfo.popupOpen}
    title="Model, effort and context"
    onclick={toggle}
  >
    {#if percent === null}
      <span>{sessionText(info)} · context –</span>
    {:else}
      <span>{sessionText(info)}</span>
      <span class="muted">· context</span>
      <span class="track" aria-hidden="true">
        <span class="fill" style:width="{percent}%" style:background={usageColor(percent)}></span>
      </span>
      <span style:color={usageColor(percent)}>{percent}%</span>
    {/if}
  </button>
  {#if sessionInfo.popupOpen}
    <SessionPopup {info} anchor={button} />
  {/if}
{/if}

<style>
  .item {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    height: 100%;
    padding: 0 var(--space-8);
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .item:hover,
  .item.open {
    background: var(--bg-selected);
  }
  .item:focus-visible {
    /* The status bar cuts off anything outside it. */
    outline-offset: calc(-1 * var(--focus-ring-width));
  }
  .muted {
    color: var(--text-muted);
  }
  .track {
    display: flex;
    width: var(--context-meter-width);
    height: var(--usage-bar-height);
    border-radius: calc(var(--usage-bar-height) / 2);
    background: var(--bg-selected);
    overflow: hidden;
  }
  .item:hover .track,
  .item.open .track {
    background: var(--border-strong);
  }
</style>
