import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { $, browser, expect } from '@wdio/globals'
import { closeAllTabs, openRecent, press, runInTerminal, tabs, treeItem } from '../support/app.ts'
import { PROJECT_NAME, sandbox } from '../support/sandbox.ts'

/** How long a file made in the terminal may take to show up. */
const FILE_WAIT_MS = 10_000

describe('tabs and shortcuts', () => {
  beforeEach(closeAllTabs)

  it('opens, switches and closes tabs with the keyboard', async () => {
    await $('button*=Just a terminal').click()
    await expect(tabs()).toBeElementsArrayOfSize(1)

    await press('Ctrl+Shift+T')
    await expect(tabs()).toBeElementsArrayOfSize(2)
    const [first, second] = await tabs()
    await expect(second).toHaveAttribute('aria-selected', 'true')

    await press('Ctrl+Tab')
    await expect(first).toHaveAttribute('aria-selected', 'true')
    await press('Ctrl+Shift+Tab')
    await expect(second).toHaveAttribute('aria-selected', 'true')

    await press('Ctrl+Shift+W')
    await expect(tabs()).toBeElementsArrayOfSize(1)
    await press('Ctrl+Shift+W')
    await expect(tabs()).toBeElementsArrayOfSize(0)
    await expect($('h1*=CodeDesk')).toBeDisplayed()
  })

  it('runs what is typed in the terminal', async () => {
    const made = join(sandbox().project, 'typed-by-e2e')
    await openRecent(PROJECT_NAME)

    await runInTerminal(`touch ${made}`)
    await browser.waitUntil(() => existsSync(made), { timeout: FILE_WAIT_MS })
    // The file panel follows the folder by itself.
    await expect(treeItem('typed-by-e2e')).toBeDisplayed()
  })

  it('hides and shows the sidebar', async () => {
    await $('button*=Just a terminal').click()
    const sidebar = $('aside[aria-label="Sidebar"]')
    await expect(sidebar).toBeDisplayed()
    await press('Ctrl+Shift+B')
    await expect(sidebar).not.toBeDisplayed()
    await press('Ctrl+Shift+B')
    await expect(sidebar).toBeDisplayed()
  })
})
