/** Ids of every app command. Use these, never string literals. */
export const COMMAND_IDS = {
  toggleSidebar: 'layout.toggleSidebar',
  toggleViewer: 'layout.toggleViewer',
  focusSidebar: 'layout.focusSidebar',
  terminalCopy: 'terminal.copy',
  terminalPaste: 'terminal.paste',
  terminalFind: 'terminal.find',
  newTab: 'tabs.new',
  newTabInFolder: 'tabs.newInFolder',
  closeTab: 'tabs.close',
  nextTab: 'tabs.next',
  previousTab: 'tabs.previous',
  /** Prefix: `tabs.goTo1` … `tabs.goTo9` (see `goToTabCommandId`). */
  goToTab: 'tabs.goTo',
  openSettings: 'settings.open',
  quit: 'app.quit',
} as const

/** Id of the "go to tab N" command (N = 1…9). */
export function goToTabCommandId(n: number): string {
  return `${COMMAND_IDS.goToTab}${n}`
}

export type CommandId = (typeof COMMAND_IDS)[keyof typeof COMMAND_IDS]
