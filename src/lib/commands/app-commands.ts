import { tick } from 'svelte'
import { TAB_SHORTCUT_COUNT } from '../constants'
import type { ActiveTerminalStore } from '../stores/active-terminal.svelte'
import type { LayoutStore } from '../stores/layout.svelte'
import type { TabActions } from '../stores/tab-actions.svelte'
import type { TabsStore } from '../stores/tabs.svelte'
import { focusSidebar, sidebarHasFocus } from '../ui/sidebar-focus'
import { COMMAND_IDS, goToTabCommandId } from './ids'
import type { Command, CommandRegistry } from './registry'

/** What the app commands act on. */
export interface AppCommandTargets {
  layout: LayoutStore
  terminal: ActiveTerminalStore
  tabs: TabsStore
  tabActions: TabActions
  /** Close the app (asks first while agents run). */
  quit: () => void
}

/** `Alt+1` … `Alt+9` (like GNOME Terminal, ui-spec §6). */
function goToTabCommands(tabs: TabsStore): Command[] {
  return Array.from({ length: TAB_SHORTCUT_COUNT }, (_, i) => ({
    id: goToTabCommandId(i + 1),
    title: `Go to tab ${i + 1}`,
    shortcut: `Alt+${i + 1}`,
    run: () => tabs.selectIndex(i),
  }))
}

/**
 * Register the app's commands (layout toggles; terminal copy / paste / find;
 * tabs). Shortcuts follow ui-spec §6. Returns a function that removes them again.
 */
export function registerAppCommands(
  registry: CommandRegistry,
  { layout, terminal, tabs, tabActions, quit }: AppCommandTargets,
): () => void {
  const tabCommands: Command[] = [
    {
      id: COMMAND_IDS.newTab,
      title: 'New tab here',
      shortcut: 'Ctrl+Shift+T',
      run: () => void tabActions.newTabHere(),
    },
    {
      id: COMMAND_IDS.newTabInFolder,
      title: 'New tab in folder…',
      shortcut: 'Ctrl+Shift+O',
      run: () => void tabActions.newTabInFolder(),
    },
    {
      id: COMMAND_IDS.closeTab,
      title: 'Close tab',
      shortcut: 'Ctrl+Shift+W',
      run: () => void tabActions.closeActive(),
    },
    {
      id: COMMAND_IDS.nextTab,
      title: 'Next tab',
      shortcut: 'Ctrl+Tab',
      run: () => tabs.selectNext(1),
    },
    {
      id: COMMAND_IDS.previousTab,
      title: 'Previous tab',
      shortcut: 'Ctrl+Shift+Tab',
      run: () => tabs.selectNext(-1),
    },
    ...goToTabCommands(tabs),
  ]
  const offs = [
    ...tabCommands.map((command) => registry.register(command)),
    registry.register({
      id: COMMAND_IDS.toggleSidebar,
      title: 'Toggle sidebar',
      shortcut: 'Ctrl+Shift+B',
      run: () => layout.toggleSidebar(),
    }),
    registry.register({
      id: COMMAND_IDS.focusSidebar,
      title: 'Focus sidebar / terminal',
      shortcut: 'Ctrl+Shift+E',
      run: () => {
        if (sidebarHasFocus()) {
          terminal.current?.focus()
          return
        }
        if (!layout.sidebarVisible) layout.toggleSidebar()
        // After the sidebar is drawn.
        void tick().then(() => focusSidebar())
      },
    }),
    registry.register({
      id: COMMAND_IDS.toggleViewer,
      title: 'Toggle viewer',
      shortcut: 'Ctrl+Shift+\\',
      run: () => layout.toggleViewer(),
    }),
    registry.register({
      id: COMMAND_IDS.quit,
      title: 'Quit',
      shortcut: 'Ctrl+Shift+Q',
      run: quit,
    }),
    registry.register({
      id: COMMAND_IDS.openSettings,
      title: 'Settings',
      shortcut: 'Ctrl+,',
      run: () => tabs.openSettings(),
    }),
    registry.register({
      id: COMMAND_IDS.terminalCopy,
      title: 'Copy',
      shortcut: 'Ctrl+Shift+C',
      run: () => terminal.current?.copy(),
    }),
    registry.register({
      id: COMMAND_IDS.terminalPaste,
      title: 'Paste',
      shortcut: 'Ctrl+Shift+V',
      run: () => terminal.current?.paste(),
    }),
    registry.register({
      id: COMMAND_IDS.terminalFind,
      title: 'Find in terminal',
      shortcut: 'Ctrl+Shift+F',
      run: () => terminal.current?.find(),
    }),
  ]
  return () => offs.forEach((off) => off())
}
