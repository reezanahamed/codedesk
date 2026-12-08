<script lang="ts">
  import { USAGE_WARNING_PERCENT } from '../../lib/constants'
  import type { SessionInfo } from '../../lib/ipc/usage'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { sessionInfo } from '../../lib/stores/session-info.svelte'
  import { tabLabel, tabs } from '../../lib/stores/tabs.svelte'
  import { CLAUDE_AGENT } from '../../lib/stores/usage.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import { usageColor } from '../../lib/ui/usage-level'
  import { formatTokens } from '../../lib/utils/format'
  import { contextRows, contextTotals, effortText } from './session-text'

  interface Props {
    info: SessionInfo
    /** The status bar button: gets the focus back, and isn't "outside". */
    anchor?: HTMLElement
  }

  let { info, anchor }: Props = $props()
  let popup = $state<HTMLElement>()

  const isClaude = $derived(info.agent === CLAUDE_AGENT)
  const title = $derived(
    tabs.active ? tabLabel(tabs.active, serverFolders.homeAt(tabs.active.location)) : info.agent,
  )
  const totals = $derived(contextTotals(info, sessionInfo.context))
  const rows = $derived(sessionInfo.context ? contextRows(sessionInfo.context) : [])
  const listState = $derived(sessionInfo.contextState)
  const note = $derived.by(() => {
    if (!isClaude) return 'Codex gives only the totals, not a full list.'
    if (totals && totals.percent >= USAGE_WARNING_PERCENT) {
      return 'Almost full. Type /compact in claude to make space.'
    }
    return 'Like /context in claude, but MCP and some system tools count as Messages. Costs no tokens.'
  })

  $effect(() => popup?.focus())

  function close() {
    sessionInfo.close()
    anchor?.focus()
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    close()
  }

  function onWindowPointerDown(event: PointerEvent) {
    const target = event.target as Node
    if (!popup?.contains(target) && !anchor?.contains(target)) sessionInfo.close()
  }
</script>

<svelte:window onpointerdown={onWindowPointerDown} />

<div
  class="popup"
  role="dialog"
  aria-label="Session details"
  tabindex="-1"
  bind:this={popup}
  {onkeydown}
>
  <div class="head">
    <span class="tab">{title}</span>
    <IconButton icon="close" size="header" label="Close" tooltip="left" onclick={close} />
  </div>
  {#if !info.found}
    {#if isClaude}
      <p class="note">
        Nothing known yet. If this stays, start claude again in a new tab: it was probably started
        before it was connected.
      </p>
    {:else}
      <p class="note">
        Not known yet. Send codex a message: model and context show a few seconds after it starts
        working. If two codex tabs start at the same moment, the next message decides.
      </p>
    {/if}
  {:else}
    <dl class="facts">
      <div>
        <dt>Model</dt>
        <dd>{info.model ?? '–'}</dd>
      </div>
      <div>
        <dt>Effort</dt>
        <dd>{effortText(info) ?? '–'}</dd>
      </div>
    </dl>
    {#if totals}
      <div class="totals">
        <span class="used">Context {Math.round(totals.percent)}% used</span>
        <span class="mono">
          {formatTokens(totals.usedTokens)} / {formatTokens(totals.windowTokens)}
        </span>
      </div>
      <div class="bar" aria-hidden="true">
        {#each rows.filter((row) => row.inBar) as row (row.name)}
          <span style:width="{row.percent}%" style:background={row.color}></span>
        {:else}
          <span style:width="{totals.percent}%" style:background={usageColor(totals.percent)}
          ></span>
        {/each}
      </div>
    {:else}
      <p class="note">Context: known after {info.agent}'s next reply.</p>
    {/if}
    <div role="status">
      {#if listState === 'loading'}
        <p class="loading">Asking claude for the list… (about 4 seconds)</p>
      {:else if listState === 'failed'}
        <p class="note">
          The full list couldn't be read. Type <code>/context</code> in claude to see it.
        </p>
      {/if}
    </div>
    {#if listState === 'loaded'}
      <ul class="rows">
        {#each rows as row (row.name)}
          <li>
            <span class="swatch" style:background={row.color} aria-hidden="true"></span>
            <span class="name">{row.name}</span>
            <span class="mono">{formatTokens(row.tokens)}</span>
            <span class="percent">{row.percent.toFixed(1)}%</span>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="foot">
      <span class="foot-note">{note}</span>
      {#if isClaude}
        <Button
          size="sm"
          disabled={listState === 'loading'}
          onclick={() => void sessionInfo.refresh()}
        >
          Refresh
        </Button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .popup {
    /* Fixed: the status bar cuts off anything outside it. */
    position: fixed;
    right: var(--session-popup-offset-right);
    bottom: var(--session-popup-offset-bottom);
    z-index: var(--z-menu);
    display: flex;
    flex-direction: column;
    gap: var(--space-12);
    width: var(--session-popup-width);
    padding: var(--space-16);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-menu);
    color: var(--text);
    font-size: var(--font-size-base);
    white-space: normal;
  }
  .popup:focus {
    outline: none;
  }
  .head,
  .totals,
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-10);
  }
  .tab {
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-12);
    margin: 0;
    padding-bottom: var(--space-12);
    border-bottom: var(--border-width) solid var(--border);
  }
  dt {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  dd {
    margin: 0;
    font-weight: var(--font-weight-medium);
    overflow-wrap: anywhere;
  }
  .used {
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }
  .mono,
  .percent,
  code {
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
  }
  .mono {
    color: var(--text-muted);
  }
  .bar {
    display: flex;
    gap: var(--space-2);
    height: var(--context-bar-height);
    border-radius: var(--radius-sm);
    background: var(--bg-selected);
    overflow: hidden;
  }
  .note,
  .loading {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .loading {
    padding: var(--space-12) 0;
  }
  code {
    color: var(--text);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    margin: 0;
    padding: 0;
    font-size: var(--font-size-code);
    list-style: none;
  }
  .rows li {
    display: flex;
    align-items: center;
    gap: var(--space-10);
  }
  .swatch {
    width: var(--context-swatch-size);
    height: var(--context-swatch-size);
    border-radius: var(--space-2);
  }
  .name {
    flex: 1;
  }
  .percent {
    width: var(--context-percent-width);
    text-align: right;
  }
  .foot {
    padding-top: var(--space-10);
    border-top: var(--border-width) solid var(--border);
  }
  .foot-note {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
