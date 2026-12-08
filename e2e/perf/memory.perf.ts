/**
 * Start and idle memory (tech-spec §8): measured alike for the app and for the
 * empty window of `pnpm perf:baseline`; the app's budgets are on top of the empty
 * window's (decision #233). The start is measured before the tests, without the
 * test runner (`perf.conf.ts`).
 */
import { browser, expect } from '@wdio/globals'
import { PERF_APP } from '../perf.conf.ts'
import { closeAllTabs, openRecent } from '../support/app.ts'
import {
  appMemoryMb,
  BASELINE,
  BUDGET,
  newestProcess,
  overBaseline,
  record,
  recorded,
  RESULT,
} from '../support/measure.ts'
import { PROJECT_NAME } from '../support/sandbox.ts'

/** Time for the app to settle before the memory is read. */
const SETTLE_MS = 3000

describe('start and memory (tech-spec §8)', () => {
  it('loads its page soon after the launch', () => {
    const { value, budget } = recorded(RESULT.start)
    if (budget !== undefined) expect(value).toBeLessThanOrEqual(budget)
  })

  it('stays small with one tab', async () => {
    if (!BASELINE) {
      await closeAllTabs()
      await openRecent(PROJECT_NAME)
    }
    await browser.pause(SETTLE_MS)
    const value = appMemoryMb(newestProcess(PERF_APP))
    const budget = overBaseline(RESULT.memory, BUDGET.idleMemoryAddedMb)
    record({ name: RESULT.memory, value, unit: 'MB', budget })
    if (budget !== undefined) expect(value).toBeLessThanOrEqual(budget)
  })
})
