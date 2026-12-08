/**
 * Keyboard only (ui-spec §7 "full keyboard use", step 12.21, short): open a
 * folder from the welcome screen, reach the file panel and back (Ctrl+Shift+E),
 * open a file, answer a dialog and open the settings, without the mouse.
 */
import { $, browser, expect } from '@wdio/globals'
import {
  ENTER,
  activeTab,
  closeAllTabs,
  dialog,
  press,
  runInTerminal,
  tabs,
} from '../support/app.ts'
import { PROJECT_FILES, PROJECT_NAME } from '../support/sandbox.ts'

/** WebDriver's keys. */
const TAB = ''
const ESCAPE = ''
const ARROW_DOWN = ''
/** More presses than any screen here needs to reach a control. */
const MAX_PRESSES = 30
/** The question before closing a tab where a program runs. */
const CLOSE_TAB_TITLE = 'Close this tab?'
/** The file opened with the keyboard. */
const FILE = PROJECT_FILES[0]

/** What has the focus: its role, text and whether it is in the sidebar or a terminal. */
async function focused(): Promise<{
  text: string
  role: string
  sidebar: boolean
  terminal: boolean
}> {
  return browser.execute(() => {
    const element = document.activeElement
    return {
      text: element?.textContent ?? '',
      role: element?.getAttribute('role') ?? element?.tagName.toLowerCase() ?? '',
      sidebar: element?.closest('aside[aria-label="Sidebar"]') != null,
      terminal: element?.closest('.xterm') != null,
    }
  })
}

/** Text of the file panel's selected row. */
async function selectedRow(): Promise<string> {
  return browser.execute(
    () => document.querySelector('[role="treeitem"][aria-selected="true"]')?.textContent ?? '',
  )
}

/** Presses `key` until `done` says the focus is where it should be. */
async function pressUntil(
  key: string,
  done: (now: Awaited<ReturnType<typeof focused>>) => boolean | Promise<boolean>,
  what: string,
): Promise<void> {
  for (let press = 0; press < MAX_PRESSES; press++) {
    if (await done(await focused())) return
    await browser.keys(key)
  }
  throw new Error(`the keyboard did not reach ${what}`)
}

describe('keyboard only', () => {
  before(async () => {
    await closeAllTabs()
  })

  it('opens a folder from the welcome screen with Tab and Enter', async () => {
    await pressUntil(
      TAB,
      (now) => now.role === 'button' && now.text.includes(`~/${PROJECT_NAME}`),
      'the recent folder',
    )
    await browser.keys(ENTER)
    await expect(tabs()).toBeElementsArrayOfSize(1)
    await expect(activeTab()).toHaveText(PROJECT_NAME, { containing: true })
  })

  it('goes to the file panel and back to the terminal', async () => {
    await browser.waitUntil(async () => (await focused()).terminal, {
      timeoutMsg: 'the new tab did not focus its terminal',
    })
    await press('Ctrl+Shift+E')
    await browser.waitUntil(async () => (await focused()).role === 'tree', {
      timeoutMsg: 'Ctrl+Shift+E did not focus the file panel',
    })
    await pressUntil(ARROW_DOWN, async () => (await selectedRow()).includes(FILE), FILE)
    // The tree keeps the focus and rings its selected row (ui-spec §7).
    const ring = await browser.execute(() => {
      const row = document.activeElement?.querySelector('[aria-selected="true"]')
      return row ? getComputedStyle(row).outlineStyle : 'none'
    })
    expect(ring).not.toBe('none')
    await browser.keys(ENTER)
    await expect($('section[aria-label="Viewer"] .path')).toHaveText(FILE)

    await press('Ctrl+Shift+E')
    await browser.waitUntil(async () => (await focused()).terminal, {
      timeoutMsg: 'Ctrl+Shift+E did not go back to the terminal',
    })
  })

  it('answers a dialog and opens the settings', async () => {
    // Closing a tab while a program runs asks first; Escape keeps the tab.
    await runInTerminal('sleep 60')
    await press('Ctrl+Shift+W')
    await expect(dialog(CLOSE_TAB_TITLE)).toBeDisplayed()
    await browser.keys(ESCAPE)
    await expect(dialog(CLOSE_TAB_TITLE)).not.toBeDisplayed()
    await expect(tabs()).toBeElementsArrayOfSize(1)
    await press('Ctrl+C')

    await press('Ctrl+,')
    await expect(activeTab()).toHaveText('settings', { containing: true })
    await pressUntil(TAB, (now) => now.role === 'switch', 'a settings switch')
    await press('Ctrl+Shift+W')
    await expect(activeTab()).toHaveText(PROJECT_NAME, { containing: true })
  })
})
