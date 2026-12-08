/**
 * Mocha root hooks for every E2E and perf test file (`mochaOpts.require`). A
 * failing root hook fails the run, unlike a WebdriverIO hook (which only logs).
 */
import { browser } from '@wdio/globals'
import { UNEXPECTED_ERROR_TITLE } from '../../src/lib/constants.ts'

export const mochaHooks = {
  /** An error nothing handled shows as "Something went wrong" (12.20): never in a test. */
  async afterEach(): Promise<void> {
    const text = await browser.execute(() =>
      [...document.querySelectorAll('[role="alert"]')].map((toast) => toast.textContent).join('\n'),
    )
    if (text.includes(UNEXPECTED_ERROR_TITLE)) throw new Error(`unexpected error popup: ${text}`)
  },
}
