import { tick } from 'svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { ActiveTerminalStore } from '../stores/active-terminal.svelte'
import { LayoutStore } from '../stores/layout.svelte'
import type { TabActions } from '../stores/tab-actions.svelte'
import { TabsStore } from '../stores/tabs.svelte'
import { registerAppCommands } from './app-commands'
import { CommandRegistry } from './registry'

vi.mock('../ipc/config', () => ({ configGet: vi.fn(), configSet: vi.fn() }))

function key(code: string, mods: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', { code, ...mods })
}

function setup() {
  const registry = new CommandRegistry()
  const tabs = new TabsStore()
  for (const folder of ['/a', '/b', '/c']) tabs.add(folder)
  const tabActions = {
    newTabHere: vi.fn(),
    newTabInFolder: vi.fn(),
    closeActive: vi.fn(),
  } as unknown as TabActions
  const quit = vi.fn()
  const layout = new LayoutStore()
  const terminal = new ActiveTerminalStore()
  registerAppCommands(registry, { layout, terminal, tabs, tabActions, quit })
  return { registry, tabs, tabActions, quit, layout, terminal }
}

describe('app shortcuts', () => {
  it('Ctrl+Shift+Q quits; plain Ctrl+Q stays with the terminal', () => {
    const { registry, quit } = setup()
    expect(registry.handleKeydown(key('KeyQ', { ctrlKey: true }))).toBe(false)
    expect(registry.handleKeydown(key('KeyQ', { ctrlKey: true, shiftKey: true }))).toBe(true)
    expect(quit).toHaveBeenCalledOnce()
  })
})

describe('tab shortcuts (ui-spec §6)', () => {
  it('Ctrl+Shift+T / O / W run the tab actions', () => {
    const { registry, tabActions } = setup()
    const ctrlShift = { ctrlKey: true, shiftKey: true }
    expect(registry.handleKeydown(key('KeyT', ctrlShift))).toBe(true)
    expect(registry.handleKeydown(key('KeyO', ctrlShift))).toBe(true)
    expect(registry.handleKeydown(key('KeyW', ctrlShift))).toBe(true)
    expect(tabActions.newTabHere).toHaveBeenCalledOnce()
    expect(tabActions.newTabInFolder).toHaveBeenCalledOnce()
    expect(tabActions.closeActive).toHaveBeenCalledOnce()
  })

  it('plain Ctrl+O and Ctrl+T stay with the terminal (nano, readline)', () => {
    const { registry } = setup()
    expect(registry.handleKeydown(key('KeyO', { ctrlKey: true }))).toBe(false)
    expect(registry.handleKeydown(key('KeyT', { ctrlKey: true }))).toBe(false)
  })

  it('Ctrl+Tab / Ctrl+Shift+Tab cycle, Alt+N jumps', () => {
    const { registry, tabs } = setup()
    const folder = () => tabs.active?.folder
    registry.handleKeydown(key('Tab', { ctrlKey: true }))
    expect(folder()).toBe('/a') // wrapped from the last tab
    registry.handleKeydown(key('Tab', { ctrlKey: true, shiftKey: true }))
    expect(folder()).toBe('/c')
    registry.handleKeydown(key('Digit2', { altKey: true }))
    expect(folder()).toBe('/b')
    expect(registry.handleKeydown(key('Digit9', { altKey: true }))).toBe(true)
    expect(folder()).toBe('/b') // no 9th tab
  })
})

describe('Ctrl+Shift+E: sidebar ↔ terminal (12.21)', () => {
  afterEach(() => document.body.replaceChildren())

  function page() {
    const sidebar = document.createElement('aside')
    sidebar.setAttribute('aria-label', 'Sidebar')
    const tree = document.createElement('div')
    tree.setAttribute('role', 'tree')
    tree.tabIndex = 0
    sidebar.append(tree)
    document.body.append(sidebar)
    return tree
  }

  it('shows and focuses the sidebar from the terminal, and goes back', async () => {
    const tree = page()
    const { registry, layout, terminal } = setup()
    const focus = vi.fn()
    terminal.set({ copy: vi.fn(), paste: vi.fn(), find: vi.fn(), focus })
    layout.toggleSidebar() // hidden
    const shortcut = () => key('KeyE', { ctrlKey: true, shiftKey: true })

    expect(registry.handleKeydown(shortcut())).toBe(true)
    await tick()
    expect(layout.sidebarVisible).toBe(true)
    expect(document.activeElement).toBe(tree)

    registry.handleKeydown(shortcut())
    expect(focus).toHaveBeenCalledOnce()
  })
})
