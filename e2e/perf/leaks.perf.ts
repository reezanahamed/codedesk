/**
 * Leak check (Phase 12, step 12.17): open and close 100 tabs, open 500 files in
 * the viewer; afterwards the app's memory and its page elements must be back
 * near where they were (decision #241). Measured after a warm-up round (half of
 * it): the page's JavaScript engine keeps ~20 MB for reuse during the first
 * rounds and stays there; a leak would grow again in every round.
 */
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { browser, expect } from '@wdio/globals'
import { PERF_APP } from '../perf.conf.ts'
import { closeAllTabs, openRecent, press, tabs } from '../support/app.ts'
import { appMemoryMb, BUDGET, newestProcess, record } from '../support/measure.ts'
import { PROJECT_NAME, sandbox } from '../support/sandbox.ts'

const TAB_ROUNDS = 100
const FILE_OPENS = 500
/** Different files the 500 opens go through, one after the other. */
const FILES = 25
/** The warm-up round: half of the measured one. */
const WARM_UP_TABS = TAB_ROUNDS / 2
const WARM_UP_FILE_OPENS = FILE_OPENS / 2
/** Time for the app to settle (and free memory) before the memory is read. */
const SETTLE_MS = 5000

const fileName = (index: number) => `leak-${String(index).padStart(2, '0')}.txt`
const fileText = (index: number) => `leak check file ${index}`

/** Opens and closes a second tab `rounds` times (its shell is idle: no question). */
async function openAndCloseTabs(rounds: number): Promise<void> {
  for (let round = 0; round < rounds; round++) {
    await press('Ctrl+Shift+T')
    await expect(tabs()).toBeElementsArrayOfSize(2)
    await press('Ctrl+Shift+W')
    await expect(tabs()).toBeElementsArrayOfSize(1)
  }
}

/** In the page: clicks the files in turn, each until its text is in the viewer. */
async function openFiles(opens: number): Promise<void> {
  await browser.execute(
    async (opens, files) => {
      const frame = () => new Promise((resolve) => requestAnimationFrame(resolve))
      const viewer = () => document.querySelector('section[aria-label="Viewer"] .cm-content')
      for (let open = 0; open < opens; open++) {
        const index = open % files
        const name = `leak-${String(index).padStart(2, '0')}.txt`
        const row = [...document.querySelectorAll<HTMLElement>('[role="treeitem"]')].find((item) =>
          item.textContent?.includes(name),
        )
        if (!row) throw new Error(`no row for ${name}`)
        row.click()
        while (!viewer()?.textContent?.includes(`leak check file ${index}`)) await frame()
      }
    },
    opens,
    FILES,
  )
}

/** The app's memory once it has settled (MB), and the elements of its page. */
async function settled(): Promise<{ mb: number; elements: number }> {
  await browser.pause(SETTLE_MS)
  const elements = await browser.execute(() => document.querySelectorAll('*').length)
  return { mb: appMemoryMb(newestProcess(PERF_APP)), elements }
}

describe('leak check (12.17)', () => {
  it('gives memory back after 100 tabs and 500 files', async () => {
    const { project } = sandbox()
    for (let index = 0; index < FILES; index++) {
      writeFileSync(join(project, fileName(index)), `${fileText(index)}\n`)
    }
    await closeAllTabs()
    await openRecent(PROJECT_NAME)
    await openAndCloseTabs(WARM_UP_TABS)
    await openFiles(WARM_UP_FILE_OPENS)
    const before = await settled()

    await openAndCloseTabs(TAB_ROUNDS)
    await openFiles(FILE_OPENS)
    const after = await settled()

    record({ name: 'leak check: memory before', value: before.mb, unit: 'MB' })
    const budget = before.mb + BUDGET.leakGrowthMb
    record({
      name: 'leak check: memory after 100 tabs, 500 files',
      value: after.mb,
      unit: 'MB',
      budget,
    })
    await closeAllTabs()
    expect(after.mb).toBeLessThanOrEqual(budget)
    expect(after.elements).toBe(before.elements)
  })
})
