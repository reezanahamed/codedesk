<script lang="ts">
  import { COMMAND_IDS } from '../../lib/commands/ids'
  import { commands } from '../../lib/commands/registry'
  import { layout } from '../../lib/stores/layout.svelte'
  import { tabs } from '../../lib/stores/tabs.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'

  const sidebarShortcut = $derived(commands.shortcutOf(COMMAND_IDS.toggleSidebar))
  const settingsShortcut = $derived(commands.shortcutOf(COMMAND_IDS.openSettings))
</script>

<nav class="activity" aria-label="Views">
  <IconButton
    size="activity"
    icon="files"
    label="Files"
    shortcut={sidebarShortcut}
    tooltip="right"
    active={layout.sidebarVisible && layout.activity === 'files'}
    onclick={() => layout.setActivity('files')}
  />
  <IconButton
    size="activity"
    icon="server"
    label="SSH hosts"
    tooltip="right"
    active={layout.sidebarVisible && layout.activity === 'ssh'}
    onclick={() => layout.setActivity('ssh')}
  />
  <div class="spacer"></div>
  <IconButton
    size="activity"
    icon="settings"
    label="Settings"
    shortcut={settingsShortcut}
    tooltip="right"
    active={tabs.settingsActive}
    onclick={() => tabs.openSettings()}
  />
</nav>

<style>
  .activity {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-4);
    width: var(--activity-width);
    padding: var(--space-8) 0;
    border-right: var(--border-width) solid var(--border);
    background: var(--bg-panel);
  }
  .spacer {
    flex: 1;
  }
</style>
