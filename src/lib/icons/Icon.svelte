<script lang="ts">
  import { ICONS, type IconDef, type IconName } from './icons'

  interface Props {
    name: IconName
    /** CSS size, normally a token such as `var(--icon-sm)`. */
    size?: string
    /** Accessible name. Without it the icon is decorative (`aria-hidden`). */
    label?: string
  }

  let { name, size = 'var(--icon-md)', label }: Props = $props()
  const icon: IconDef = $derived(ICONS[name])
</script>

<svg
  class="icon"
  style:width={size}
  style:height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={icon.strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {#each icon.shapes as shape, i (i)}
    {#if shape.tag === 'path'}
      <path d={shape.d} />
    {:else if shape.tag === 'rect'}
      <rect x={shape.x} y={shape.y} width={shape.width} height={shape.height} rx={shape.rx} />
    {:else}
      <circle cx={shape.cx} cy={shape.cy} r={shape.r} />
    {/if}
  {/each}
</svg>

<style>
  .icon {
    flex-shrink: 0;
    display: block;
  }
</style>
