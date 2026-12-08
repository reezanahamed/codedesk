<script lang="ts">
  import { fsOpenExternal } from '../../lib/ipc/fs'
  import type { AppError } from '../../lib/ipc/types'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import type { ViewedFile } from '../../lib/stores/viewer.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import { isLocal } from '../../lib/utils/folder-ref'
  import { formatBytes } from '../../lib/utils/format'
  import { folderName as lastPart } from '../../lib/utils/paths'

  // A file that isn't text (mockup screen 9).
  interface Props {
    file: ViewedFile
    title?: string
  }

  let { file, title = "Binary file — can't show it as text" }: Props = $props()

  const details = $derived(
    [lastPart(file.path), file.version && formatBytes(file.version.size)]
      .filter(Boolean)
      .join(' · '),
  )

  function openExternal() {
    fsOpenExternal(file.folder, file.path).catch((error: AppError) =>
      toasts.error("Couldn't open the file", error),
    )
  }
</script>

<EmptyState centered icon="file-binary" {title}>
  <span class="details">{details}</span>
  {#if isLocal(file.folder)}
    <Button onclick={openExternal}>Open with system app</Button>
  {:else}
    <!-- Downloading from a server comes in v2 (Phase 10 out of scope). -->
    <span class="details">It is on the server; apps here can't open it.</span>
  {/if}
</EmptyState>

<style>
  .details {
    color: var(--text-dim);
    font-family: var(--font-mono);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
  }
</style>
