import { browser, expect } from '@wdio/globals'
import {
  activeTab,
  closeAllTabs,
  openRecent,
  runInTerminal,
  waitForPrompt,
} from '../support/app.ts'
import { PROJECT_NAME } from '../support/sandbox.ts'

/** The state word of the active tab (read by screen readers, ui-spec §7). */
const tabState = () => activeTab().$('.visually-hidden')
/** A bit more than `PTY_FOREGROUND_POLL_INTERVAL` (core-common limits). */
const PROGRAM_POLL_MS = 600

describe('agent state', () => {
  before(closeAllTabs)

  it('follows what the agent reports', async () => {
    await openRecent(PROJECT_NAME)
    await expect(tabState()).toHaveElementProperty('textContent', 'shell')

    // `claude` is the fake agent of the sandbox (e2e/support/fake-claude.sh).
    await runInTerminal('claude')
    await expect(tabState()).toHaveElementProperty('textContent', 'idle')
    await runInTerminal('fix the bug')
    await expect(tabState()).toHaveElementProperty('textContent', 'needs you')
    await runInTerminal('yes')
    await expect(tabState()).toHaveElementProperty('textContent', 'done')

    // It quits after its work: "done" stays until the user types again.
    await runInTerminal('bye')
    await expect(tabState()).toHaveElementProperty('textContent', 'done')
    // The app looks at the program in front every 400 ms; a person isn't faster.
    await waitForPrompt()
    await browser.pause(PROGRAM_POLL_MS)
    await runInTerminal('true')
    await expect(tabState()).toHaveElementProperty('textContent', 'shell')
  })
})
