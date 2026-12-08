/**
 * The budgets of tech-spec §8 for the app's work (start and memory:
 * `memory.perf.ts`). Times are taken inside the page (WebDriver's own delay
 * doesn't count) and end at the frame after the change, when it is on screen.
 */
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { browser, expect } from '@wdio/globals'
import { closeAllTabs, openRecent, press, treeItem } from '../support/app.ts'
import { BUDGET, median, nativeEchoMs, record } from '../support/measure.ts'
import { timeClick } from '../support/timing.ts'
import { BIG_NAME, PROJECT_NAME, sandbox } from '../support/sandbox.ts'

/** tech-spec §8: "Open folder with 10k entries". */
const BIG_FOLDER_FILES = 10_000
const BIG_FOLDER_DIRS = 20
/** Opens of the 10k folder (the first one is cold); the middle one counts. */
const BIG_FOLDER_OPENS = 3
/** tech-spec §8: "Open 1 MB file in viewer". */
const BIG_FILE_BYTES = 1024 * 1024
const BIG_FILE = 'one-megabyte.txt'
const BIG_FILE_FIRST_LINE = 'first line of the big file'
/** Key presses for the echo time; the middle one counts. */
const ECHO_SAMPLES = 20
/** Pause between two key presses (`native-echo.py` waits the same). */
const ECHO_GAP_MS = 50
/** Times (performance.now) of one key press in the page. */
interface EchoTimes {
  started: number
  /** The output with the echo reached the page (a Tauri callback ran). */
  arrived: number
  /** The start of the first frame after that. */
  frame: number
  /** The echo is in the terminal's rows (drawn in that frame or a later one). */
  shown: number
}

/**
 * In the page: types `samples` keys into the shown terminal, one at a time, and
 * times each until its echo is drawn. Notes when output reaches the page by
 * wrapping the Tauri callbacks (`__TAURI_INTERNALS__.callbacks`, a Map: the
 * terminal's output channel is one of them) while it measures.
 */
async function timeEchoes(samples: number, gapMs: number): Promise<EchoTimes[]> {
  type Callback = (data: unknown) => unknown
  const internals = (
    window as unknown as { __TAURI_INTERNALS__: { callbacks: Map<number, Callback> } }
  ).__TAURI_INTERNALS__
  const frame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve))
  const rows = [...document.querySelectorAll('.xterm-rows')].find(
    (row) => row.getClientRects().length > 0,
  )
  const input = rows?.closest('.xterm')?.querySelector('textarea')
  if (!rows || !input) throw new Error('no terminal is shown')
  input.focus()
  const count = () => (rows.textContent?.match(/z/g) ?? []).length
  const arrivals: { at: number; frame: number | null }[] = []
  const originals = new Map(internals.callbacks)
  for (const [id, callback] of originals) {
    internals.callbacks.set(id, (data) => {
      const arrival = { at: performance.now(), frame: null as number | null }
      arrivals.push(arrival)
      requestAnimationFrame((start) => (arrival.frame = start))
      return callback(data)
    })
  }
  const measured: EchoTimes[] = []
  try {
    for (let i = 0; i < samples; i++) {
      const before = count()
      arrivals.length = 0
      const shown = new Promise<number>((resolve) => {
        const observer = new MutationObserver(() => {
          if (count() === before) return
          observer.disconnect()
          resolve(performance.now())
        })
        observer.observe(rows, { subtree: true, childList: true, characterData: true })
      })
      const started = performance.now()
      // Like an input method: the WebDriver plugin sends no `keypress` (12.13a).
      input.dispatchEvent(new InputEvent('input', { data: 'z', inputType: 'insertText' }))
      const shownAt = await shown
      // The frame start of the last arrival is set in the next frame at the latest.
      await frame()
      const arrival = arrivals.filter((each) => each.at <= shownAt).at(-1)
      if (!arrival || arrival.frame === null) throw new Error('the echo came by no callback')
      measured.push({ started, arrived: arrival.at, frame: arrival.frame, shown: shownAt })
      await new Promise((resolve) => setTimeout(resolve, gapMs))
    }
  } finally {
    for (const [id, callback] of originals) {
      if (internals.callbacks.has(id)) internals.callbacks.set(id, callback)
    }
  }
  return measured
}

/** Set by the files store when a folder's entries arrive (`ROOT_LISTED_MARK`). */
const ROOT_LISTED_MARK = 'files:root-listed'

describe('performance budgets (tech-spec §8)', () => {
  before(async () => {
    await closeAllTabs()
  })

  it('shows the first rows of a folder with 10k entries soon', async () => {
    const { big } = sandbox()
    for (let i = 1; i <= BIG_FOLDER_DIRS; i++) mkdirSync(join(big, `dir${i}`))
    for (let i = 1; i <= BIG_FOLDER_FILES; i++) writeFileSync(join(big, `file${i}.txt`), '')
    const panel: number[] = []
    const tab: number[] = []
    for (let open = 0; open < BIG_FOLDER_OPENS; open++) {
      await closeAllTabs()
      const times = await timeClick('button.recent-row', `~/${BIG_NAME}`, '[role="treeitem"]', {
        since: ROOT_LISTED_MARK,
      })
      if (times.sinceMark === null) throw new Error(`the page set no "${ROOT_LISTED_MARK}" mark`)
      panel.push(times.sinceMark)
      tab.push(times.total)
    }
    const times = { sinceMark: median(panel), total: median(tab) }
    const list = (times: number[]) => times.map((ms) => ms.toFixed(0)).join(', ')
    console.log(`PERF 10k folder, each open: file panel ${list(panel)}; tab ${list(tab)}`)
    record({
      name: 'folder with 10k entries → first rows (file panel)',
      value: times.sinceMark,
      unit: 'ms',
      budget: BUDGET.bigFolderMs,
    })
    record({
      name: 'new tab with a 10k folder → first rows',
      value: times.total,
      unit: 'ms',
      budget: BUDGET.newTabBigFolderMs,
    })
    expect(times.sinceMark).toBeLessThanOrEqual(BUDGET.bigFolderMs)
    expect(times.total).toBeLessThanOrEqual(BUDGET.newTabBigFolderMs)
  })

  it('shows a 1 MB file in the viewer soon', async () => {
    await closeAllTabs()
    const line = 'x'.repeat(99)
    const lines = Math.ceil(BIG_FILE_BYTES / (line.length + 1))
    const text = [BIG_FILE_FIRST_LINE, ...Array.from({ length: lines }, () => line)].join('\n')
    writeFileSync(join(sandbox().project, BIG_FILE), text)
    await openRecent(PROJECT_NAME)
    await expect(treeItem(BIG_FILE)).toBeDisplayed()
    const shown = `section[aria-label="Viewer"] .cm-content`
    const { total: value } = await timeClick('[role="treeitem"]', BIG_FILE, shown)
    record({ name: '1 MB file → viewer', value, unit: 'ms', budget: BUDGET.viewerMs })
    expect(value).toBeLessThanOrEqual(BUDGET.viewerMs)
  })

  it('echoes a key press soon', async () => {
    await closeAllTabs()
    await openRecent(PROJECT_NAME)
    const { env, project } = sandbox()
    const native = median(nativeEchoMs(ECHO_SAMPLES, env, project))
    const samples = await browser.execute(timeEchoes, ECHO_SAMPLES, ECHO_GAP_MS)
    // The typed line is not run.
    await press('Ctrl+U')
    const part = (of: (sample: EchoTimes) => number) => median(samples.map(of))
    const parts = {
      toPage: part((s) => s.arrived - s.started),
      frameWait: part((s) => s.frame - s.arrived),
      inPage: part((s) => s.shown - s.frame),
    }
    console.log(
      `PERF echo parts (median): to the page ${parts.toPage.toFixed(1)} ms, wait for the ` +
        `frame ${parts.frameWait.toFixed(1)} ms, drawing ${parts.inPage.toFixed(1)} ms`,
    )
    record({ name: 'key press → echo, no terminal app (pty)', value: native, unit: 'ms' })
    record({
      name: 'key press → echo on screen (median)',
      value: part((s) => s.shown - s.started),
      unit: 'ms',
    })
    // A native terminal pays the pty echo and the wait for its next frame too.
    const added = part((s) => s.arrived - s.started - native + (s.shown - s.frame))
    record({ name: 'key press → echo, added', value: added, unit: 'ms', budget: BUDGET.echoMs })
    expect(added).toBeLessThanOrEqual(BUDGET.echoMs)
  })
})
