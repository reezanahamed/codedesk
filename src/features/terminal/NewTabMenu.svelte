<script lang="ts">
  import { COMMAND_IDS } from '../../lib/commands/ids'
  import { commands } from '../../lib/commands/registry'
  import { openRecentPlace, recentPlaceKey, recentPlaceText } from '../../lib/stores/recent-places'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { connectionText, connectionTone, ssh } from '../../lib/stores/ssh.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabFolderName, tabs } from '../../lib/stores/tabs.svelte'
  import Menu from '../../lib/ui/Menu.svelte'
  import MenuItem from '../../lib/ui/MenuItem.svelte'
  import MenuLabel from '../../lib/ui/MenuLabel.svelte'
  import MenuSeparator from '../../lib/ui/MenuSeparator.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'

  interface Props {
    anchor?: HTMLElement
    onclose: () => void
  }

  let { anchor, onclose }: Props = $props()

  // Screen 3 (ui-spec §5.2).
  const here = $derived(
    tabs.active
      ? tabFolderName(
          { ...tabs.active, folder: tabActions.hereFolder() },
          serverFolders.homeAt(tabs.active.location),
        )
      : '~',
  )
</script>

<Menu label="New tab" {anchor} {onclose}>
  <MenuItem
    shortcut={commands.shortcutOf(COMMAND_IDS.newTab)}
    onselect={() => void tabActions.newTabHere()}
  >
    <span class="keep">New tab here</span>
    <span class="mono here" title={here}>({here})</span>
  </MenuItem>
  <MenuItem
    shortcut={commands.shortcutOf(COMMAND_IDS.newTabInFolder)}
    onselect={() => void tabActions.newTabInFolder()}
  >
    New tab in folder…
  </MenuItem>
  {#if serverFolders.recentEverywhere.length > 0}
    <MenuSeparator />
    <MenuLabel text="Recent folders" />
    {#each serverFolders.recentEverywhere as item (recentPlaceKey(item))}
      <MenuItem compact onselect={() => void openRecentPlace(item)}>
        <span class="dir" class:remote={item.kind === 'server'}>{recentPlaceText(item)}</span>
      </MenuItem>
    {/each}
  {/if}
  <MenuSeparator />
  <MenuLabel text="On a server" />
  {#each ssh.hosts as host (host.id)}
    {@const connection = ssh.connectionOfHost(host.id)}
    <MenuItem compact onselect={() => void ssh.open(host)}>
      <StatusDot tone={connectionTone(connection)} />
      {host.name}
      <span class="later">{connectionText(connection)}</span>
    </MenuItem>
  {/each}
  <MenuItem compact onselect={() => ssh.newHost()}>
    <span class="later">Add host…</span>
  </MenuItem>
</Menu>

<style>
  .mono {
    color: var(--text-muted);
    font-family: var(--font-mono);
  }
  .keep {
    flex-shrink: 0;
    white-space: nowrap;
  }
  /* A long place (a server folder) ends with … instead of wrapping. */
  .here {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dir {
    overflow: hidden;
    color: var(--dir);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .remote {
    color: var(--success);
  }
  .later {
    color: var(--text-dim);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
  }
</style>
