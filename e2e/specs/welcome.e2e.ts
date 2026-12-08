import { $, expect } from '@wdio/globals'
import { closeAllTabs, openRecent, tabs, treeItem } from '../support/app.ts'
import { PROJECT_FILES, PROJECT_NAME } from '../support/sandbox.ts'

describe('welcome screen', () => {
  before(closeAllTabs)

  it('opens a recent folder in a new tab', async () => {
    await expect($('h1*=CodeDesk')).toBeDisplayed()
    await openRecent(PROJECT_NAME)

    // A tab with a terminal, and the folder's files in the file panel.
    await expect(tabs()).toBeElementsArrayOfSize(1)
    await expect($('.xterm')).toBeDisplayed()
    for (const file of PROJECT_FILES) {
      await expect(treeItem(file)).toBeDisplayed()
    }
  })
})
