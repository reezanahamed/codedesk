/**
 * tech-spec §8 "`cat` 100 MB file": ≤ 3× the time of the system's native terminal
 * (GNOME Terminal) on the same machine (decision #84), no UI freeze, `Ctrl+C`
 * stops it at once (what these mean in numbers: decision #238; DOM checked too
 * since decision #239). The same command times `cat` inside the shell in both
 * terminals: a terminal that reads its output slower makes `cat` wait longer.
 * GNOME Terminal opens a window on the desktop for its run.
 */
import { appendFileSync, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import { browser, expect } from '@wdio/globals'
import { closeAllTabs, openRecent, press, runInTerminal, terminalText } from '../support/app.ts'
import { BUDGET, record } from '../support/measure.ts'
import { PROJECT_NAME, configFile, sandbox } from '../support/sandbox.ts'

const MB = 1024 * 1024
/** tech-spec §8: "`cat` 100 MB file". */
const BIG_OUTPUT_BYTES = 100 * MB
/** One line of the file (with its number in front): plain text, ~80 characters. */
const LINE_TEXT = 'the quick brown fox jumps over the lazy dog 0123456789 abcdefghij'
const LINE_NUMBER_DIGITS = 8
/** The file is written in parts of this size. */
const WRITE_PART_BYTES = 4 * MB
/** The slowest `cat` seen was 23 s (DOM, Phase 02); room for a slower run. */
const CAT_TIMEOUT_MS = 120_000
/** The flood runs this long before `Ctrl+C`. */
const FLOOD_MS = 2000
/** The `Ctrl+C` test: one long line again and again. */
const FLOOD_COMMAND = 'yes "$(printf %0100d 0)"'
/** The WebGL renderer draws into a canvas; the DOM renderer has none. */
const WEBGL_CANVAS = '.xterm-screen canvas'

/** Paths of this test's files in the sandbox. */
function paths() {
  const { root } = sandbox()
  return {
    big: join(root, 'hundred-megabytes.txt'),
    result: join(root, 'cat-ms.txt'),
    size: join(root, 'terminal-size.txt'),
  }
}

/** The 100 MB file, made once. */
function writeBigFile(path: string): void {
  if (existsSync(path)) return
  writeFileSync(path, '')
  let lineNumber = 0
  let written = 0
  while (written < BIG_OUTPUT_BYTES) {
    const lines: string[] = []
    let part = 0
    while (part < WRITE_PART_BYTES) {
      const line = `${String(lineNumber++).padStart(LINE_NUMBER_DIGITS, '0')} ${LINE_TEXT}\n`
      lines.push(line)
      part += line.length
    }
    appendFileSync(path, lines.join(''))
    written += part
  }
}

/** The shell command: times `cat` of `big` and writes the ms into `result`. */
const catCommand = (big: string, result: string) =>
  `s=$(date +%s%N); cat ${big}; e=$(date +%s%N); echo $(( (e - s) / 1000000 )) > ${result}`

/** Waits for the `result` file of `catCommand` and reads it. */
async function catResultMs(result: string): Promise<number> {
  await browser.waitUntil(() => existsSync(result) && readFileSync(result, 'utf8').trim() !== '', {
    timeout: CAT_TIMEOUT_MS,
    interval: 200,
    timeoutMsg: '`cat` did not end',
  })
  const ms = Number(readFileSync(result, 'utf8').trim())
  rmSync(result)
  return ms
}

/** Turns the GPU setting on or off by editing the settings file (the app follows it). */
async function useWebgl(on: boolean): Promise<void> {
  const settings = configFile('settings.json')
  const file = JSON.parse(readFileSync(settings, 'utf8')) as { terminal?: object }
  writeFileSync(settings, JSON.stringify({ ...file, terminal: { ...file.terminal, gpu: on } }))
  await browser.waitUntil(
    async () =>
      (await browser.execute((canvas) => document.querySelector(canvas) !== null, WEBGL_CANVAS)) ===
      on,
    { timeoutMsg: `the terminal did not switch WebGL ${on ? 'on' : 'off'}` },
  )
}

/** In the page: starts noting the longest time between two frames. */
async function startFrameWatch(): Promise<void> {
  await browser.execute(() => {
    const watch = { last: performance.now(), longest: 0, on: true }
    ;(window as unknown as { frameWatch: typeof watch }).frameWatch = watch
    const step = (now: number) => {
      watch.longest = Math.max(watch.longest, now - watch.last)
      watch.last = now
      if (watch.on) requestAnimationFrame(step)
    }
    requestAnimationFrame(step)
  })
}

/** In the page: stops the frame watch; the longest time between two frames, in ms. */
async function stopFrameWatch(): Promise<number> {
  return await browser.execute(() => {
    const watch = (window as unknown as { frameWatch: { longest: number; on: boolean } }).frameWatch
    watch.on = false
    return watch.longest
  })
}

/** `cat` of the big file in a new tab of the app; with the terminal's size. */
async function catInApp(renderer: 'webgl' | 'dom'): Promise<number> {
  const { big, result, size } = paths()
  await closeAllTabs()
  await openRecent(PROJECT_NAME)
  await useWebgl(renderer === 'webgl')
  await startFrameWatch()
  await runInTerminal(`stty size > ${size}; ${catCommand(big, result)}`)
  const ms = await catResultMs(result)
  const longestFrame = await stopFrameWatch()
  record({
    name: `cat 100 MB (${renderer}): longest time between two frames`,
    value: longestFrame,
    unit: 'ms',
    budget: BUDGET.longestFrameMs,
  })
  await useWebgl(false)
  expect(longestFrame).toBeLessThanOrEqual(BUDGET.longestFrameMs)
  return ms
}

describe('throughput (tech-spec §8)', () => {
  const times = { native: 0, webgl: 0, dom: 0 }

  before(async () => {
    writeBigFile(paths().big)
    await closeAllTabs()
  })

  it('runs `cat` of 100 MB in the app (WebGL, the default)', async () => {
    times.webgl = await catInApp('webgl')
    record({ name: 'cat 100 MB (webgl)', value: times.webgl, unit: 'ms' })
  })

  it('runs `cat` of 100 MB in the app (DOM, without GPU)', async () => {
    times.dom = await catInApp('dom')
    record({ name: 'cat 100 MB (dom)', value: times.dom, unit: 'ms' })
  })

  it('runs the same in GNOME Terminal, at the same size', async () => {
    const { big, result, size } = paths()
    const [rows, cols] = readFileSync(size, 'utf8').trim().split(' ')
    execFileSync('gnome-terminal', [
      '--wait',
      `--geometry=${cols}x${rows}`,
      '--',
      'bash',
      '-c',
      catCommand(big, result),
    ])
    times.native = await catResultMs(result)
    record({ name: 'cat 100 MB (GNOME Terminal)', value: times.native, unit: 'ms' })
  })

  it('is at most a few times slower than GNOME Terminal', () => {
    const budget = times.native * BUDGET.catTimesNative
    for (const renderer of ['webgl', 'dom'] as const) {
      record({
        name: `cat 100 MB (${renderer}) vs native`,
        value: times[renderer],
        unit: 'ms',
        budget,
      })
    }
    expect(times.webgl).toBeLessThanOrEqual(budget)
    expect(times.dom).toBeLessThanOrEqual(budget)
  })

  it('stops a flood at once with Ctrl+C', async () => {
    await closeAllTabs()
    await openRecent(PROJECT_NAME)
    await runInTerminal(FLOOD_COMMAND)
    await browser.pause(FLOOD_MS)
    // In the page: from the key press until the prompt is back on screen.
    await browser.execute(() => {
      const state = window as unknown as { stopped: Promise<number> }
      state.stopped = new Promise((resolve) => {
        const pressed = (event: KeyboardEvent) => {
          if (!event.ctrlKey || event.key !== 'c') return
          window.removeEventListener('keydown', pressed, true)
          const started = performance.now()
          const rows = [...document.querySelectorAll('.xterm-rows')].find(
            (row) => row.getClientRects().length > 0,
          )
          const check = () => {
            if (rows?.textContent?.trimEnd().endsWith('$')) resolve(performance.now() - started)
            else requestAnimationFrame(check)
          }
          requestAnimationFrame(check)
        }
        window.addEventListener('keydown', pressed, true)
      })
    })
    await press('Ctrl+C')
    const value = await browser.execute(
      async () => await (window as unknown as { stopped: Promise<number> }).stopped,
    )
    expect(await terminalText()).toContain('^C')
    record({ name: 'Ctrl+C in a flood → prompt back', value, unit: 'ms', budget: BUDGET.ctrlCMs })
    expect(value).toBeLessThanOrEqual(BUDGET.ctrlCMs)
  })
})
