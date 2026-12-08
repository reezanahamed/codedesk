/**
 * Speed tests (tech-spec §8): the E2E setup on the `perf` build (`pnpm perf`
 * builds it first). Results: `target/perf-results.json`. With `PERF_TARGET=baseline`
 * (`pnpm perf:baseline`, run first by `pnpm perf`): start and memory of an empty
 * Tauri window, which set the app's budgets for both (decision #233).
 */
import { fileURLToPath } from 'node:url'
import type { TauriCapabilities } from '@wdio/tauri-service'
import {
  BASELINE,
  BUDGET,
  clearResults,
  overBaseline,
  record,
  RESULT,
  startMs,
} from './support/measure.ts'
import { sandbox } from './support/sandbox.ts'
import { config as e2e } from './wdio.conf.ts'

/** The `perf` cargo profile's build (release speed, the test plugin inside). */
export const PERF_APP = fileURLToPath(
  new URL(`../target/perf/${BASELINE ? 'perf-baseline' : 'codedesk'}`, import.meta.url),
)

/**
 * One speed test may take this long: `cat` 100 MB took 23 s here (DOM). A test's
 * own `this.timeout()` is not used under WebdriverIO.
 */
const PERF_TEST_TIMEOUT_MS = 180_000

const app: TauriCapabilities = { browserName: 'tauri', 'tauri:options': { application: PERF_APP } }

export const config: WebdriverIO.Config = {
  ...e2e,
  // Memory first: measured on an app that hasn't done the other tests yet.
  specs: BASELINE
    ? ['./perf/memory.perf.ts']
    : [
        './perf/memory.perf.ts',
        './perf/budgets.perf.ts',
        './perf/reattach.perf.ts',
        './perf/throughput.perf.ts',
        './perf/leaks.perf.ts',
      ],
  capabilities: [app],
  mochaOpts: { ...e2e.mochaOpts, timeout: PERF_TEST_TIMEOUT_MS },
  // Before the workers start, so nothing else runs during the starts. A test
  // checks the budget (`memory.perf.ts`).
  onPrepare: async () => {
    clearResults()
    const value = await startMs(PERF_APP, sandbox().env)
    const budget = overBaseline(RESULT.start, BUDGET.startAddedMs)
    record({ name: RESULT.start, value, unit: 'ms', budget })
  },
}
