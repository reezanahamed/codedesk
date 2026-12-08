/**
 * Moving the keyboard focus between the terminal and the sidebar (12.21): in the
 * terminal, Tab and Shift+Tab belong to the shell, so a keyboard user needs a
 * shortcut to reach the file panel and the hosts list.
 */

/** The sidebar (`Sidebar.svelte`). */
export const SIDEBAR_SELECTOR = 'aside[aria-label="Sidebar"]'
/** What gets the focus in the sidebar: its tree or list first, else any control. */
const SIDEBAR_FOCUS_TARGETS = [
  '[role="tree"]',
  '[role="listbox"]',
  'button:not([disabled]), [tabindex="0"], input, a[href]',
]

/** `true` while the focus is inside the sidebar. */
export function sidebarHasFocus(root: Document = document): boolean {
  return root.activeElement?.closest(SIDEBAR_SELECTOR) != null
}

/** Focuses the sidebar's tree or list (or its first control). `false`: nothing to focus. */
export function focusSidebar(root: Document = document): boolean {
  const sidebar = root.querySelector(SIDEBAR_SELECTOR)
  for (const selector of SIDEBAR_FOCUS_TARGETS) {
    const target = sidebar?.querySelector<HTMLElement>(selector)
    if (target) {
      target.focus()
      return true
    }
  }
  return false
}
