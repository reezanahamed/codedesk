/** Steps many end-to-end tests share. */
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { $, $$, browser, expect } from '@wdio/globals'

/** WebDriver's Enter key. */
export const ENTER = ''
/** WebDriver's Escape key. */
const ESCAPE = '\uE00C'

/** WebDriver names of the modifiers in shortcut text ("Ctrl+Shift+T"). */
const MODIFIER_KEYS: Record<string, string> = {
  Ctrl: 'Control',
  Shift: 'Shift',
  Alt: 'Alt',
}
/** WebDriver names of the special keys in shortcut text. */
const SPECIAL_KEYS: Record<string, string> = { Tab: '' }

/** Where the helper is installed in the server user's home. */
const HELPER_DIR = '.aterm'
/** Copying the helper (0.8 MB) over SSH and starting it. */
const HELPER_INSTALL_MS = 30_000

/** The dialog with `title`. */
export const dialog = (title: string) => $(`[role="dialog"]*=${title}`)

/** The tabs of the tab bar. */
export const tabs = () => $$('[role="tab"]')

/** The selected tab. */
export const activeTab = () => $('[role="tab"][aria-selected="true"]')

/** The file panel row of `name` (a folder's name ends with `/`). */
export const treeItem = (name: string) => $(`[role="treeitem"]*=${name}`)

/**
 * Opens a recent folder of the welcome screen (`name` is in the home folder),
 * with its files in the sidebar (a test before may have left another view).
 */
export async function openRecent(name: string): Promise<void> {
  await $(`button.recent-row*=~/${name}`).click()
  await expect(activeTab()).toBeDisplayed()
  await showView('Files')
}

/** Presses an app shortcut, written as in the app ("Ctrl+Shift+T"). */
export async function press(shortcut: string): Promise<void> {
  const parts = shortcut.split('+')
  const key = parts.pop() ?? ''
  const modifiers = parts.map((part) => MODIFIER_KEYS[part] ?? part)
  await browser.keys([...modifiers, SPECIAL_KEYS[key] ?? key.toLowerCase()])
}

/** Shows a view of the sidebar: `Files` or `SSH hosts` (not on the welcome screen). */
export async function showView(name: string): Promise<void> {
  await $(`nav[aria-label="Views"] button[aria-label="${name}"]`).click()
}

/**
 * Back to the welcome screen: closes every tab. The app runs once for all test
 * files, so each file starts with this.
 */
export async function closeAllTabs(): Promise<void> {
  for (const close of await $$('[aria-label^="Close tab"]')) await close.click()
  await expect(tabs()).toBeElementsArrayOfSize(0)
  await expect($('h1*=CodeDesk')).toBeDisplayed()
}

/**
 * Types a command into the active terminal and runs it. The text goes in as one
 * text input (like an input method), because the WebDriver plugin sends no
 * `keypress`, and xterm takes the space key only from that. Enter is a real key.
 */
export async function runInTerminal(command: string): Promise<void> {
  // Every tab keeps its terminal in the page; the active tab's is shown.
  let shown: WebdriverIO.Element | undefined
  for (const terminal of await $$('.xterm')) {
    if (await terminal.isDisplayed()) shown = terminal
  }
  if (!shown) throw new Error('no terminal is shown')
  await shown.click()
  await browser.execute((text) => {
    const input = document.activeElement
    if (!(input instanceof HTMLTextAreaElement)) throw new Error('the terminal has no focus')
    input.dispatchEvent(new InputEvent('input', { data: text, inputType: 'insertText' }))
  }, command)
  await browser.keys(ENTER)
}

/** The text of the active terminal (needs `terminal.gpu: false`, see the sandbox). */
export async function terminalText(): Promise<string> {
  return browser.execute(() => {
    const rows = document.querySelectorAll('.xterm-rows')
    // Every tab keeps its terminal in the page; the shown one is visible.
    const shown = [...rows].find((row) => row.getClientRects().length > 0)
    return shown?.textContent ?? ''
  })
}

/** Waits until the shell shows its prompt (`$` at the end) again. */
export async function waitForPrompt(): Promise<void> {
  await browser.waitUntil(async () => (await terminalText()).trimEnd().endsWith('$'), {
    timeoutMsg: 'the shell prompt did not come back',
  })
}

/**
 * Waits until the helper is installed in the server user's home: the sandbox's
 * `home` (sshd's `SetEnv HOME`), and until the app uses it for `server` (a
 * name in the SSH hosts view). Answers the install question when it shows.
 */
export async function waitForHelper(home: string, server: string): Promise<void> {
  const question = $('[role="dialog"]')
  let answered = false
  await browser.waitUntil(
    async () => {
      // The install question may show a moment after the menu click; answered
      // once (a second click while it installs would disturb it).
      const install = (await question.isExisting()) && question.$('button*=Install')
      if (!answered && install && (await install.isExisting())) {
        await install.click()
        answered = true
      }
      return existsSync(join(home, HELPER_DIR, 'bin'))
    },
    { timeout: HELPER_INSTALL_MS, timeoutMsg: 'the helper was not installed' },
  )
  // Installed is not yet in use: a terminal opened before that isn't kept. In use,
  // the server's menu no longer offers to install it.
  await showView('SSH hosts')
  await browser.waitUntil(
    async () => {
      await $(`button[aria-label="Actions for ${server}"]`).click()
      const offered = await $('[role="menuitem"]*=Keep terminals running').isExisting()
      await browser.keys(ESCAPE)
      return !offered
    },
    { timeout: HELPER_INSTALL_MS, timeoutMsg: 'the app did not start using the helper' },
  )
}
