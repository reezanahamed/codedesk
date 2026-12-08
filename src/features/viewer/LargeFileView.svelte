<script lang="ts">
  import { VIEWER_MAX_FILE_BYTES } from '../../lib/constants'
  import { viewer, type ViewedFile } from '../../lib/stores/viewer.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import EmptyState from '../../lib/ui/EmptyState.svelte'
  import { formatBytes } from '../../lib/utils/format'

  // A text file above the limit: ask before opening a part of it (mockup screen 10).
  interface Props {
    file: ViewedFile
  }

  let { file }: Props = $props()
</script>

<EmptyState
  centered
  icon="warning"
  iconTone="warning"
  title="This file is large ({formatBytes(file.version?.size ?? 0)})"
  text="Opening very big files can make the app slow."
>
  <Button variant="primary" onclick={() => void viewer.showFirstPart(file)}>
    Show first {formatBytes(VIEWER_MAX_FILE_BYTES)}
  </Button>
</EmptyState>
