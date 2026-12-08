<script lang="ts">
  import { VIEWER_MAX_FILE_BYTES } from '../../lib/constants'
  import { COMMAND_IDS } from '../../lib/commands/ids'
  import { commands } from '../../lib/commands/registry'
  import { currentTime } from '../../lib/stores/clock.svelte'
  import { layout } from '../../lib/stores/layout.svelte'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { tabFolder, tabs } from '../../lib/stores/tabs.svelte'
  import { viewer } from '../../lib/stores/viewer.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import IconButton from '../../lib/ui/IconButton.svelte'
  import StatusDot from '../../lib/ui/StatusDot.svelte'
  import type { DotTone } from '../../lib/ui/types'
  import { formatBytes } from '../../lib/utils/format'
  import { displayPath } from '../../lib/utils/paths'
  import { timeAgo } from '../../lib/utils/time'
  import BinaryView from './BinaryView.svelte'
  import CodeView from './CodeView.svelte'
  import ImageView from './ImageView.svelte'
  import LargeFileView from './LargeFileView.svelte'

  // Read-only viewer (ui-spec §5.7): the file of the active tab's folder.
  const file = $derived(viewer.file(tabFolder(tabs.active)))
  const content = $derived(file?.content ?? null)
  const closeShortcut = $derived(commands.shortcutOf(COMMAND_IDS.toggleViewer))
  let code = $state<ReturnType<typeof CodeView>>()

  const notes = $derived.by(() => {
    if (!file || file.error) return []
    const list: { tone: DotTone; text: string }[] = []
    // A server's file (workflow 07 step 5): which server, which folder.
    const server = tabs.active?.server
    if (server) {
      const root = displayPath(file.folder.root, serverFolders.homeAt(file.folder.location))
      list.push({ tone: 'success', text: `On ${server} · ${root}` })
    }
    if (file.changedBy.length > 0 && file.version) {
      // Several at once: it can't be known which of them it was.
      const names = file.changedBy.join(' or ')
      const when = timeAgo(file.version.modifiedMs, currentTime())
      list.push({ tone: 'accent', text: `Changed by ${names} · ${when}` })
    }
    if (content?.kind !== 'text') return list
    if (content.truncated && file.version) {
      const [shown, all] = [VIEWER_MAX_FILE_BYTES, file.version.size].map(formatBytes)
      list.push({ tone: 'warning', text: `Showing the first ${shown} of ${all}` })
    }
    if (content.lossy) {
      list.push({ tone: 'warning', text: 'Not valid UTF-8: some characters show as �' })
    }
    return list
  })

  // Plain Ctrl+F is allowed here: it only works while the focus is in the viewer,
  // so terminal programs never lose it (ui-spec §6).
  function onkeydown(event: KeyboardEvent) {
    const plainCtrl = event.ctrlKey && !event.shiftKey && !event.altKey && !event.metaKey
    if (!plainCtrl || event.code !== 'KeyF' || !code) return
    event.preventDefault()
    code.openFind()
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (shortcut for the focused content) -->
<section class="viewer" style:width="{layout.viewerWidthShown}px" aria-label="Viewer" {onkeydown}>
  <div class="header">
    <span class="path" title={file?.path}>{file?.path ?? 'No file open'}</span>
    {#if file}<span class="readonly">read-only</span>{/if}
    <div class="spacer"></div>
    <IconButton
      size="header"
      icon="close"
      label="Close viewer"
      shortcut={closeShortcut}
      tooltipAlign="end"
      onclick={() => layout.toggleViewer()}
    />
  </div>
  {#each notes as note (note.text)}
    <div class="note"><StatusDot tone={note.tone} />{note.text}</div>
  {/each}
  {#if !file}
    <EmptyState
      centered
      icon="files"
      title="No file open"
      text="Click a file in the list, or a file path in the terminal."
    />
  {:else if file.error}
    <EmptyState centered icon="error" title="Can't show this file" text={file.error.message} />
  {:else}
    {#key file}
      {#if content?.kind === 'text'}
        <CodeView bind:this={code} {file} text={content.text} />
      {:else if content?.kind === 'image'}
        <ImageView {file} mime={content.mime} />
      {:else if content?.kind === 'binary'}
        <BinaryView {file} />
      {:else if content?.kind === 'tooLarge'}
        <LargeFileView {file} />
      {/if}
    {/key}
  {/if}
</section>

<style>
  .viewer {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-viewer);
  }
  .header {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-10);
    height: var(--viewer-header-height);
    padding: 0 var(--space-8) 0 var(--space-14);
    border-bottom: var(--border-width) solid var(--border);
    background: var(--bg-panel);
  }
  .path {
    min-width: 0;
    overflow: hidden;
    font-family: var(--font-mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .readonly {
    color: var(--text-dim);
    font-size: var(--font-size-xs);
  }
  .spacer {
    flex: 1;
  }
  .note {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    padding: var(--space-8) var(--space-14);
    border-bottom: var(--border-width) solid var(--border);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
