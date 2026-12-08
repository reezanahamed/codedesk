/**
 * Updates (13.8): the app finds a newer version on the release server, downloads
 * it, checks its signature and offers it. This test build is not a package, so
 * "Restart now" must refuse to install instead of writing over the program.
 */
import { $, expect } from '@wdio/globals'
import { TEST_UPDATE_VERSION } from '../support/update-server.ts'

/** The first check runs 30 s after the start (`UPDATE_FIRST_CHECK_DELAY_MS`). */
const FIRST_CHECK_WAIT_MS = 50_000

describe('updates', () => {
  it('offers a signed new version; a copy not from a package refuses to install', async () => {
    const popup = $(`.toast*=New version ready — ${TEST_UPDATE_VERSION}`)
    await popup.waitForDisplayed({ timeout: FIRST_CHECK_WAIT_MS })
    await expect(popup).toHaveText(expect.stringContaining('Your tabs come back after restart.'))
    await popup.$('button=Restart now').click()
    const refused = $(".toast*=Couldn't install the update")
    await expect(refused).toBeDisplayed()
    await expect(refused).toHaveText(expect.stringContaining("wasn't installed from a package"))
    await expect(popup).not.toBeDisplayed()
  })
})
