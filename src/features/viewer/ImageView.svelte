<script lang="ts">
  import { fsReadImage } from '../../lib/ipc/fs'
  import type { ViewedFile } from '../../lib/stores/viewer.svelte'
  import { formatBytes } from '../../lib/utils/format'
  import { folderName as lastPart } from '../../lib/utils/paths'
  import BinaryView from './BinaryView.svelte'

  // Image preview (mockup screen 8). The bytes come over IPC and are shown from
  // a blob URL; an <img> never runs scripts, also not those inside an SVG.
  interface Props {
    file: ViewedFile
    mime: string
  }

  let { file, mime }: Props = $props()

  let url = $state<string | null>(null)
  let failed = $state(false)
  let dimensions = $state<string | null>(null)

  const name = $derived(lastPart(file.path))
  const details = $derived(
    [name, dimensions, file.version && formatBytes(file.version.size)].filter(Boolean).join(' · '),
  )

  // Loads again when the file changes on disk (new version).
  $effect(() => {
    const { folder, path, version } = file
    if (!version) return
    let current = true
    let created: string | null = null
    fsReadImage(folder, path)
      .then((bytes) => {
        if (!current) return
        created = URL.createObjectURL(new Blob([bytes], { type: mime }))
        failed = false
        url = created
      })
      .catch(() => {
        if (current) failed = true
      })
    return () => {
      current = false
      if (created) URL.revokeObjectURL(created)
    }
  })

  function onload(event: Event) {
    const { naturalWidth, naturalHeight } = event.currentTarget as HTMLImageElement
    // 0 = an SVG without its own size.
    dimensions = naturalWidth && naturalHeight ? `${naturalWidth} × ${naturalHeight}` : null
  }
</script>

{#if failed}
  <BinaryView {file} title="This image can't be shown here" />
{:else}
  <div class="image">
    <div class="frame">
      {#if url}
        <img src={url} alt="Preview of {name}" {onload} onerror={() => (failed = true)} />
      {/if}
    </div>
    <span class="details">{details}</span>
  </div>
{/if}

<style>
  .image {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-12);
    padding: var(--space-22);
  }
  .frame {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: var(--image-frame-min);
    max-width: 100%;
    min-height: var(--image-frame-min);
    padding: var(--space-22);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: repeating-conic-gradient(var(--checker-light) 0% 25%, var(--checker-dark) 0% 50%) 0
      0 / var(--checker-size) var(--checker-size);
    overflow: hidden;
  }
  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .details {
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-align: center;
    overflow-wrap: anywhere;
  }
</style>
