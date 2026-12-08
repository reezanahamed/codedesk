<script lang="ts">
  import { layout } from '../../lib/stores/layout.svelte'
  import { settings } from '../../lib/stores/settings.svelte'
  import FilesView from '../files/FilesView.svelte'
  import HostsView from '../ssh/HostsView.svelte'
  import UsagePanel from '../usage/UsagePanel.svelte'
</script>

<aside class="sidebar" style:width="{layout.sidebarWidth}px" aria-label="Sidebar">
  <div class="view">
    {#if layout.activity === 'files'}
      <FilesView />
    {:else}
      <HostsView />
    {/if}
  </div>
  {#if settings.value.agents.usagePanel}
    <UsagePanel />
  {/if}
</aside>

<style>
  .sidebar {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-base);
  }
  .view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
</style>
