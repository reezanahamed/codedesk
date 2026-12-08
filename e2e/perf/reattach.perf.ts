/**
 * tech-spec §8 "Re-attach to helper session: screen restored ≤ 1 s on a normal
 * connection", on the test server (the sandbox's sshd on this machine). The
 * helper's buffer is full (2 MB, `HELPER_RING_BUFFER_BYTES`) and all of it is
 * replayed into a new tab: the slowest re-attach. How long that takes depends on
 * what the output is (xterm's parsing is the slow part, 12.15f): ≤ 1 s for agent
 * screens, ≤ 2 s for any output (decision #237).
 */
import { $, browser, expect } from '@wdio/globals'
import {
  closeAllTabs,
  dialog,
  press,
  runInTerminal,
  showView,
  tabs,
  terminalText,
  waitForHelper,
} from '../support/app.ts'
import { BUDGET, record } from '../support/measure.ts'
import { SERVER_NAME, sandbox } from '../support/sandbox.ts'
import { timeClick } from '../support/timing.ts'

/** Output that fills the helper's buffer (each ~2.2 MB). */
const KEPT_OUTPUT = [
  {
    name: 'agent screen redraws',
    budget: BUDGET.reattachAgentMs,
    // Like a full-screen agent: 2000 redraws of 24 colored rows, then a clean screen.
    command: String.raw`awk 'BEGIN{for(f=0;f<2000;f++){printf "\033[H"; for(r=1;r<=24;r++) printf "\033[%d;1H\033[38;5;%dm%s\033[0m\033[K", r, (f+r)%256, "row text with some words in it"}}'; clear`,
  },
  // The worst case: every line feed scrolls the terminal.
  { name: 'short lines', command: 'seq 1 300000', budget: BUDGET.reattachAnyMs },
] as const
/** The program keeps running in the helper while the tab is closed (seconds). */
const KEEP_S = 600
/** The app draws all the output before the test goes on. */
const FILL_MS = 60_000

describe('re-attach (tech-spec §8)', () => {
  before(async function () {
    // Needs an sshd: `scripts/get-test-sshd.sh` (decision #231).
    if (!sandbox().server) this.skip()
    await closeAllTabs()
  })

  it('shows a kept terminal again soon', async () => {
    await $('button*=Connect to server').click()
    await $(`button[title="New terminal on ${SERVER_NAME}"]`).click()
    await expect(dialog(`First time connecting to ${SERVER_NAME}`)).toBeDisplayed()
    await $('button*=Trust & connect').click()
    await expect(dialog(`Keep your terminals alive on ${SERVER_NAME}?`)).toBeDisplayed()
    await $('button*=Install').click()
    await waitForHelper(sandbox().home, SERVER_NAME)

    const times: { value: number; budget: number }[] = []
    for (const [index, { name, command, budget }] of KEPT_OUTPUT.entries()) {
      // Printed last; the command line shows `kept-$((6*7))-1`, not this.
      const marker = `kept-42-${index}`
      // A new terminal runs in the helper.
      await press('Ctrl+Shift+T')
      await expect(tabs()).toBeElementsArrayOfSize(2)
      await runInTerminal(`${command}; echo kept-$((6*7))-${index}; sleep ${KEEP_S}`)
      await browser.waitUntil(async () => (await terminalText()).includes(marker), {
        timeout: FILL_MS,
        timeoutMsg: `the output (${name}) was not drawn`,
      })
      await press('Ctrl+Shift+W')
      await $('button*=Keep it running in the background').click()
      await expect(tabs()).toBeElementsArrayOfSize(1)

      await showView('SSH hosts')
      await expect($('li.running').$('button*=Open')).toBeDisplayed()
      const { total: value } = await timeClick('li.running button', 'Open', '.xterm-rows', {
        doneText: marker,
      })
      record({
        name: `re-attach, 2 MB of ${name} kept → screen restored`,
        value,
        unit: 'ms',
        budget,
      })
      times.push({ value, budget })

      await press('Ctrl+Shift+W')
      await $('button*=and close').click()
      await expect(tabs()).toBeElementsArrayOfSize(1)
    }
    await closeAllTabs()
    for (const { value, budget } of times) expect(value).toBeLessThanOrEqual(budget)
  })
})
