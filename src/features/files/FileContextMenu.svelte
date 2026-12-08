<script lang="ts">
  import { copyText } from '../../lib/ipc/clipboard'
  import { fsReveal } from '../../lib/ipc/fs'
  import type { AppError, FolderRef } from '../../lib/ipc/types'
  import type { FileRow } from '../../lib/stores/file-tree'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import { readTokenPx } from '../../lib/theme/theme'
  import Menu from '../../lib/ui/Menu.svelte'
  import MenuItem from '../../lib/ui/MenuItem.svelte'
  import { isLocal } from '../../lib/utils/folder-ref'
  import { clamp } from '../../lib/utils/math'
  import { joinPath, parentPath } from '../../lib/utils/paths'

  // Right-click menu of a file panel row (Phase 04 task list).
  interface Props {
    folder: FolderRef
    row: FileRow
    x: number
    y: number
    onclose: () => void
  }

  let { folder, row, x, y, onclose }: Props = $props()

  let anchor = $state<HTMLDivElement>()
  /** The drawn menu's height (known once it is on screen). */
  const height = $derived(anchor?.firstElementChild?.getBoundingClientRect().height ?? 0)

  // Keep the menu inside the window (a row near the bottom opens it upwards).
  const left = $derived(clamp(x, 0, window.innerWidth - readTokenPx('menu-width')))
  const top = $derived(clamp(y, 0, window.innerHeight - height))
  const rowFolder = $derived(row.kind === 'dir' ? row.key : parentPath(row.key))

  /** A new tab in the row's folder, at the same location. */
  function newTabHere() {
    const path = joinPath(folder.root, rowFolder)
    if (folder.location.kind === 'remote') void serverFolders.openHere(folder.location, path)
    else void tabActions.open(path)
  }

  function run(title: string, action: () => Promise<unknown>) {
    action().catch((error: AppError) => toasts.error(title, error))
  }
</script>

<div class="anchor" bind:this={anchor} style:left="{left}px" style:top="{top}px">
  <Menu label="File actions" {onclose}>
    <MenuItem onselect={() => run("Couldn't copy", () => copyText(joinPath(folder.root, row.key)))}>
      Copy path
    </MenuItem>
    <MenuItem onselect={() => run("Couldn't copy", () => copyText(row.key))}>
      Copy relative path
    </MenuItem>
    <MenuItem disabled={row.deleted} onselect={newTabHere}>New tab here</MenuItem>
    {#if isLocal(folder)}
      <MenuItem
        disabled={row.deleted}
        onselect={() => run("Couldn't open the file manager", () => fsReveal(folder, row.key))}
      >
        Reveal in file manager
      </MenuItem>
    {/if}
  </Menu>
</div>

<style>
  .anchor {
    position: fixed;
    z-index: var(--z-menu);
  }
</style>
