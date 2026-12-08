<script lang="ts">
  import { SETTINGS_TAB_LABEL, SIDEBAR_WIDTH, VIEWER_WIDTH } from '../../lib/constants'
  import { agents } from '../../lib/stores/agents.svelte'
  import { layout } from '../../lib/stores/layout.svelte'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabFolderName, tabs } from '../../lib/stores/tabs.svelte'
  import { usage } from '../../lib/stores/usage.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import Splitter from '../../lib/ui/Splitter.svelte'
  import AgentPopup from '../agents/AgentPopup.svelte'
  import AgentsList from '../agents/AgentsList.svelte'
  import CloseServerTabDialog from '../ssh/CloseServerTabDialog.svelte'
  import ConnectionBanner from '../ssh/ConnectionBanner.svelte'
  import SettingsPage from '../settings/SettingsPage.svelte'
  import SshDialogs from '../ssh/SshDialogs.svelte'
  import CloseTabDialog from '../terminal/CloseTabDialog.svelte'
  import TabBar from '../terminal/TabBar.svelte'
  import TerminalView from '../terminal/TerminalView.svelte'
  import ConnectClaudeUsageDialog from '../usage/ConnectClaudeUsageDialog.svelte'
  import ViewerPanel from '../viewer/ViewerPanel.svelte'
  import WelcomeScreen from '../welcome/WelcomeScreen.svelte'
  import { closeApp } from '../../lib/stores/close-app.svelte'
  import CloseAppDialog from '../app-close/CloseAppDialog.svelte'
  import ActivityBar from './ActivityBar.svelte'
  import Sidebar from './Sidebar.svelte'
  import StatusBar from './StatusBar.svelte'
  import TitleBar from './TitleBar.svelte'
  import ToastHost from './ToastHost.svelte'

  // ui-spec §3. The viewer only makes sense for a tab with a folder.
  const viewerShown = $derived(
    layout.viewerVisible && !tabs.settingsActive && tabs.active?.folder != null,
  )
  const titleFolder = $derived.by(() => {
    if (tabs.showWelcome) return undefined
    if (tabs.settingsActive) return SETTINGS_TAB_LABEL
    if (!tabs.active) return undefined
    return tabFolderName(tabs.active, serverFolders.homeAt(tabs.active.location))
  })
</script>

<svelte:window bind:innerWidth={layout.windowWidth} />

<div class="app">
  <TitleBar folder={titleFolder} onhomeclick={() => tabs.openWelcome()} />

  {#if tabs.showWelcome}
    <WelcomeScreen>
      {#snippet agentsList()}<AgentsList />{/snippet}
    </WelcomeScreen>
  {/if}
  <!-- Hidden, not removed, while Welcome is open: the terminal session must live on. -->
  {#if tabs.tabs.length > 0 || !tabs.showWelcome}
    <div class="body" hidden={tabs.showWelcome}>
      <ActivityBar />
      {#if layout.sidebarVisible}
        <Sidebar />
        <Splitter
          label="Resize sidebar"
          side="start"
          value={layout.sidebarWidth}
          min={SIDEBAR_WIDTH.min}
          max={SIDEBAR_WIDTH.max}
          onresize={(px) => layout.setSidebarWidth(px)}
          onreset={() => layout.setSidebarWidth(SIDEBAR_WIDTH.default)}
        />
      {/if}
      <div class="main">
        <TabBar />
        <!-- One terminal per tab, in creation order (reordering tabs never moves
             a terminal in the page). Inactive ones are hidden, not removed. -->
        {#if tabs.settingsOpen}
          <!-- Hidden, not removed, while a terminal is shown: the section stays. -->
          <div class="settings" hidden={!tabs.settingsActive}><SettingsPage /></div>
        {/if}
        {#if tabs.tabs.length === 0 && !tabs.settingsActive}
          <EmptyState
            centered
            icon="server"
            title="No terminal open"
            text="Pick a server in the list on the left, or add one."
          >
            <Button onclick={() => tabs.openWelcome()}>← Back to the start screen</Button>
          </EmptyState>
        {/if}
        {#each tabs.bySeq as tab (tab.id)}
          <!-- Not active behind Welcome: it gets the focus back when Welcome closes. -->
          <TerminalView
            {tab}
            active={tab.id === tabs.activeId && !tabs.showWelcome && !tabs.settingsActive}
          >
            {#snippet offlineBar(tab, connection)}<ConnectionBanner {tab} {connection} />{/snippet}
          </TerminalView>
        {/each}
      </div>
      {#if viewerShown}
        <Splitter
          label="Resize viewer"
          side="end"
          value={layout.viewerWidthShown}
          min={VIEWER_WIDTH.min}
          max={layout.viewerMax}
          onresize={(px) => layout.setViewerWidth(px)}
          onreset={() => layout.setViewerWidth(VIEWER_WIDTH.default)}
        />
        <ViewerPanel />
      {/if}
    </div>
    {#if !tabs.showWelcome}
      <StatusBar />
    {/if}
  {/if}

  {#if tabActions.pendingClose?.canKeep}
    <CloseServerTabDialog pending={tabActions.pendingClose} />
  {:else if tabActions.pendingClose}
    <CloseTabDialog
      program={tabActions.pendingClose.program}
      onconfirm={() => tabActions.confirmClose()}
      oncancel={() => tabActions.cancelClose()}
    />
  {/if}

  <SshDialogs />

  {#if closeApp.asking}
    <CloseAppDialog
      stopped={closeApp.stopped}
      keptServers={closeApp.keptServers}
      restart={closeApp.reason === 'restart'}
      onconfirm={() => void closeApp.confirm()}
      oncancel={() => closeApp.cancel()}
    />
  {/if}

  {#if usage.asking}
    <ConnectClaudeUsageDialog />
  {/if}

  <ToastHost>
    {#each agents.popups as tab (tab.id)}
      <AgentPopup {tab} />
    {/each}
  </ToastHost>
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    background: var(--bg-base);
  }
  .body[hidden] {
    display: none;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .settings[hidden] {
    display: none;
  }
  .settings {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
</style>
