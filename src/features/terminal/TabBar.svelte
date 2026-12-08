<script lang="ts">
  import { COMMAND_IDS } from '../../lib/commands/ids'
  import { commands } from '../../lib/commands/registry'
  import type { TabId } from '../../lib/ipc/types'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { layout } from '../../lib/stores/layout.svelte'
  import { connectionText, connectionTone, ssh } from '../../lib/stores/ssh.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import {
    AGENT_STATE_LABELS,
    AGENT_STATE_TONES,
    tabLabel,
    tabPlace,
    tabs,
    type Tab,
  } from '../../lib/stores/tabs.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import Tabs from '../../lib/ui/Tabs.svelte'
  import Tooltip from '../../lib/ui/Tooltip.svelte'
  import type { TabItem } from '../../lib/ui/types'
  import { SETTINGS_TAB_ID, SETTINGS_TAB_LABEL } from '../../lib/constants'
  import NewTabMenu from './NewTabMenu.svelte'

  let menuOpen = $state(false)
  let plusButton = $state<HTMLButtonElement>()

  /** Tooltip lines: where the tab works, and the program's own title if it set one. */
  function details(tab: Tab): string {
    const place = tabPlace(tab, serverFolders.homeAt(tab.location))
    return tab.title ? `${place}\n${tab.title}` : place
  }

  /** The agent's state; a server tab without one shows its connection. */
  function dot(tab: Tab) {
    const connection = ssh.connectionOf(tab)
    if (tab.server && (tab.state === 'shell' || connection?.state.kind !== 'connected')) {
      return { dot: connectionTone(connection), dotLabel: connectionText(connection) }
    }
    return { dot: AGENT_STATE_TONES[tab.state], dotLabel: AGENT_STATE_LABELS[tab.state] }
  }

  const terminalItems = $derived(
    tabs.tabs.map((tab) => ({
      id: tab.id,
      label: tabLabel(tab, serverFolders.homeAt(tab.location)),
      ...dot(tab),
      details: details(tab),
    })),
  )
  /** The settings tab (ui-spec §5.12) is always last and can't be renamed or moved. */
  const items = $derived<TabItem[]>(
    tabs.settingsOpen
      ? [
          ...terminalItems,
          { id: SETTINGS_TAB_ID, label: SETTINGS_TAB_LABEL, dot: 'off', fixed: true },
        ]
      : terminalItems,
  )
  const activeId = $derived(tabs.settingsActive ? SETTINGS_TAB_ID : tabs.activeId)

  function select(id: string) {
    if (id === SETTINGS_TAB_ID) tabs.openSettings()
    else tabs.select(asTabId(id))
  }

  function close(id: string) {
    if (id === SETTINGS_TAB_ID) tabs.closeSettings()
    else void tabActions.requestClose(asTabId(id))
  }

  // `Tabs` is a generic primitive with string ids; these are our tab ids.
  const asTabId = (id: string) => id as TabId

  /** Saving the automatic label unchanged is not a rename. */
  function rename(id: string, name: string) {
    const tab = tabs.get(asTabId(id))
    if (tab && !tab.name && name.trim() === tabLabel(tab, serverFolders.homeAt(tab.location)))
      return
    tabs.rename(asTabId(id), name)
  }
  const canShowViewer = $derived(
    !layout.viewerVisible && !tabs.settingsActive && tabs.active?.folder != null,
  )
  const viewerShortcut = $derived(commands.shortcutOf(COMMAND_IDS.toggleViewer))
</script>

<div class="tabbar">
  <Tabs
    label="Terminal tabs"
    {items}
    {activeId}
    onselect={select}
    onclose={close}
    onrename={rename}
    onreorder={(id, to) => tabs.move(asTabId(id), to)}
  >
    {#snippet after()}
      <div class="plus">
        <IconButton
          size="tab"
          icon="plus"
          label="New tab"
          expanded={menuOpen}
          bind:element={plusButton}
          onclick={() => (menuOpen = !menuOpen)}
        />
        {#if menuOpen}
          <NewTabMenu anchor={plusButton} onclose={() => (menuOpen = false)} />
        {/if}
      </div>
    {/snippet}
  </Tabs>
  <div class="spacer"></div>
  {#if canShowViewer}
    <div class="show-viewer">
      <Tooltip text="Show viewer" shortcut={viewerShortcut} align="end">
        <Button size="sm" variant="subtle" onclick={() => layout.showViewer()}>Show viewer</Button>
      </Tooltip>
    </div>
  {/if}
</div>

<style>
  .tabbar {
    flex-shrink: 0;
    display: flex;
    align-items: stretch;
    height: var(--tabbar-height);
    padding: 0 var(--space-8);
    border-bottom: var(--border-width) solid var(--border);
    background: var(--bg-panel);
  }
  .plus {
    position: relative;
    display: flex;
  }
  .plus :global([role='menu']) {
    top: 100%;
    left: 0;
  }
  .spacer {
    flex: 1;
  }
  .show-viewer {
    flex-shrink: 0;
    display: flex;
    align-items: center;
  }
</style>
