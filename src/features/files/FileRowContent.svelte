<script lang="ts">
  import type { FileRow } from '../../lib/stores/file-tree'
  import Badge from '../../lib/ui/Badge.svelte'

  // Name + git mark of one file panel row (style C, ui-spec §5.3).
  interface Props {
    row: FileRow
    selected: boolean
  }

  let { row, selected }: Props = $props()
</script>

<span
  class="name"
  class:dir={row.kind === 'dir'}
  class:other={row.kind === 'other'}
  class:dim={row.ignored}
  class:deleted={row.deleted}
  class:note={row.note}
  class:selected
>
  {row.name}{row.kind === 'dir' ? '/' : ''}
</span>
{#if row.mark}<Badge mark={row.mark} />{/if}

<style>
  .name {
    flex: 1;
    min-width: 0;
    margin-left: var(--space-4);
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: pre;
  }
  .dir {
    color: var(--dir);
  }
  .other,
  .note {
    color: var(--text-dim);
  }
  .note {
    font-style: italic;
  }
  .deleted {
    text-decoration: line-through;
  }
  /* .gitignore'd entries are dimmed, not hidden (ui-spec §5.3). A dim color,
     not opacity: dimmed blue folder names would fall below 4.5:1 contrast (§7). */
  .dim {
    color: var(--text-dim);
  }
  .selected {
    color: var(--accent);
  }
</style>
