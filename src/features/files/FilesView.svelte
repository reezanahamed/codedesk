<script lang="ts">
  import { files } from '../../lib/stores/files.svelte'
  import type { FileRow } from '../../lib/stores/file-tree'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { tabFolder, tabPlace, tabs } from '../../lib/stores/tabs.svelte'
  import { viewer } from '../../lib/stores/viewer.svelte'
  import { textSize } from '../../lib/stores/text-size.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import TreeView from '../../lib/ui/TreeView.svelte'
  import FileContextMenu from './FileContextMenu.svelte'
  import FileRowContent from './FileRowContent.svelte'
  import NoFolderView from './NoFolderView.svelte'

  // File panel, style C (ui-spec §5.3, mockup screen 2). Shows the active tab's
  // folder; the folder's state lives in the files store, so switching tabs is
  // instant and keeps expanded folders + scroll.
  const folder = $derived(tabFolder(tabs.active))
  const view = $derived(files.view(folder))
  const active = $derived(tabs.active)
  /** Files of a server: the path in green (ui-spec §5.8). */
  const remote = $derived(active?.location.kind === 'remote')
  const place = $derived(tabPlace(active, active && serverFolders.homeAt(active.location)))
  // Follows the font size setting (decision #207).
  const rowHeight = $derived(textSize.sizes['file-row-height'])
  let menu = $state<{ row: FileRow; x: number; y: number } | null>(null)
  let tree = $state<ReturnType<typeof TreeView<FileRow>>>()

  function closeMenu() {
    menu = null
    // Escape leaves focus nowhere; give it back to the tree. (A menu action that
    // opens a tab moves focus to the new terminal itself.)
    setTimeout(() => {
      if (document.activeElement === document.body) tree?.focus()
    })
  }

  function open(row: FileRow) {
    if (!folder || row.kind !== 'file' || row.deleted) return
    void viewer.open(folder, row.key)
  }

  function select(row: FileRow) {
    if (view && !row.note) view.selected = row.key
  }
</script>

<div class="header">
  {#if remote}<StatusDot tone="success" />{/if}
  <span class="root" class:remote title={folder?.root}>{place}</span>
  <IconButton icon="refresh" label="Refresh" onclick={() => view && void files.refresh(view)} />
  <IconButton
    icon="collapse"
    label="Collapse all"
    onclick={() => view && files.collapseAll(view)}
  />
</div>

{#if !folder}
  <NoFolderView />
{:else if view?.error}
  <EmptyState icon="files" title="Can't show this folder" text={view.error.message} />
{:else if view && view.listings.has('') && view.rows.length === 0}
  <EmptyState icon="files" title="Empty folder" />
{:else if view}
  {#key view.root}
    <TreeView
      bind:this={tree}
      items={view.rows}
      selectedKey={view.selected}
      label="Files"
      {rowHeight}
      bind:scrollTop={view.scrollTop}
      onselect={select}
      ontoggle={(row) => files.toggle(view, row.key)}
      onactivate={open}
      oncontextmenu={(row, x, y) => {
        if (!row.note) menu = { row, x, y }
      }}
    >
      {#snippet content(row)}
        <FileRowContent {row} selected={row.key === view.selected} />
      {/snippet}
    </TreeView>
  {/key}
{/if}

{#if menu && view}
  <FileContextMenu folder={view.folder} row={menu.row} x={menu.x} y={menu.y} onclose={closeMenu} />
{/if}

<style>
  .header {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-4);
    height: var(--panel-header-height);
    padding: 0 var(--space-6) 0 var(--space-12);
    border-bottom: var(--border-width) solid var(--border);
  }
  .root {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    white-space: pre;
    text-overflow: ellipsis;
  }
  .remote {
    color: var(--success);
  }
</style>
