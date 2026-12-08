<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    /** Accessible name, e.g. "New tab". */
    label: string
    onclose: () => void
    /** The button that opened the menu: clicks on it don't count as "outside". */
    anchor?: HTMLElement
    /** Menu items (`MenuItem`, `MenuSeparator`, `MenuLabel`). */
    children: Snippet
  }

  let { label, onclose, anchor, children }: Props = $props()
  let menu = $state<HTMLElement>()

  function items(): HTMLElement[] {
    return [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? [])]
  }

  $effect(() => {
    items()[0]?.focus()
  })

  function close() {
    onclose()
    anchor?.focus()
  }

  function onkeydown(event: KeyboardEvent) {
    const all = items()
    const index = all.indexOf(document.activeElement as HTMLElement)
    const last = all.length - 1
    let next: number | undefined
    if (event.key === 'ArrowDown') next = index >= last ? 0 : index + 1
    else if (event.key === 'ArrowUp') next = index <= 0 ? last : index - 1
    else if (event.key === 'Home') next = 0
    else if (event.key === 'End') next = last
    else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault()
      close()
      return
    }
    if (next === undefined) return
    event.preventDefault()
    all[next]?.focus()
  }

  function onWindowPointerDown(event: PointerEvent) {
    const target = event.target as Node
    if (menu?.contains(target) || anchor?.contains(target)) return
    onclose()
  }
</script>

<svelte:window onpointerdown={onWindowPointerDown} />

<!-- Item clicks bubble up here: any chosen item closes the menu. -->
<div
  class="menu"
  role="menu"
  aria-label={label}
  tabindex="-1"
  bind:this={menu}
  {onkeydown}
  onclick={(event) => {
    if ((event.target as HTMLElement).closest('[role="menuitem"]')) onclose()
  }}
>
  {@render children()}
</div>

<style>
  .menu {
    position: absolute;
    z-index: var(--z-menu);
    display: flex;
    flex-direction: column;
    width: var(--menu-width);
    padding: var(--space-6);
    border: var(--border-width) solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-menu);
  }
  .menu:focus {
    outline: none;
  }
</style>
