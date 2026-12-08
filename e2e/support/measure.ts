/** Measuring for the speed tests (tech-spec §8): processes, memory, results. */
import { execFileSync, spawn } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

/**
 * `PERF_TARGET=baseline` (`pnpm perf:baseline`): measure an empty Tauri window
 * instead of the app, to see what WebKitGTK alone costs on this machine.
 */
export const BASELINE = process.env.PERF_TARGET === 'baseline'
/** Where `pnpm perf` writes what it measured (target/ is not in git). */
const resultsFile = (baseline: boolean) =>
  fileURLToPath(
    new URL(`../../target/perf-results${baseline ? '-baseline' : ''}.json`, import.meta.url),
  )
const RESULTS_FILE = resultsFile(BASELINE)
/** tech-spec §8. */
export const BUDGET = {
  /** More than the empty window's start (decision #233). */
  startAddedMs: 300,
  /** More than the empty window's memory (decision #233). */
  idleMemoryAddedMb: 120,
  echoMs: 15,
  /** From the folder's entries arriving to rows on screen (decision #235). */
  bigFolderMs: 150,
  /** The whole new tab: click on the folder to rows on screen (decision #235). */
  newTabBigFolderMs: 400,
  viewerMs: 200,
  /** A kept terminal shown again, its full buffer of agent screens (decision #237). */
  reattachAgentMs: 1000,
  /** The same with any output, e.g. many short lines: the slowest (decision #237). */
  reattachAnyMs: 2000,
  /** `cat` 100 MB: at most this many times the native terminal's time (decision #84). */
  catTimesNative: 3,
  /** `Ctrl+C` in a flood until the prompt is back ("stops it at once", decision #238). */
  ctrlCMs: 1000,
  /** Longest time between two frames during `cat` 100 MB ("no UI freeze", decision #238). */
  longestFrameMs: 500,
  /** Memory growth allowed for 100 tabs and 500 files after a warm-up (decision #241). */
  leakGrowthMb: 20,
} as const
/** Names of the results measured for the app and for the empty window alike. */
export const RESULT = {
  start: 'start → page loaded',
  memory: 'idle memory, 1 tab (PSS)',
} as const
const BYTES_PER_KB = 1024
const KB_PER_MB = 1024
const MS_PER_S = 1000
/** Starts of the app for the start time; the middle one counts. */
const START_RUNS = 5
/** The line the app (and the baseline) prints when its page has loaded. */
const PAGE_LOADED = 'page loaded'
/** A start that takes longer failed. */
const START_TIMEOUT_MS = 30_000
/** Time for the WebKit processes of an ended app to go before the next start. */
const BETWEEN_STARTS_MS = 1000

export interface Result {
  name: string
  value: number
  unit: string
  /** None for the empty window: it only sets the budgets of the app. */
  budget?: number
}

/** The middle value (the mean of the two middle ones for an even count). */
export function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2
}

/** The results of this run so far, or of the last `pnpm perf:baseline`. */
function readResults(baseline: boolean): Result[] {
  try {
    return JSON.parse(readFileSync(resultsFile(baseline), 'utf8')) as Result[]
  } catch {
    // None yet.
    return []
  }
}

/** A result of this run, recorded before (e.g. the start, measured before the tests). */
export function recorded(name: string): Result {
  const result = readResults(BASELINE).find((each) => each.name === name)
  if (!result) throw new Error(`no result "${name}" in this run`)
  return result
}

/**
 * The budget of a result that counts on top of the empty window's (decision #233):
 * none when measuring the empty window itself.
 */
export function overBaseline(name: string, added: number): number | undefined {
  if (BASELINE) return undefined
  const base = readResults(true).find((each) => each.name === name)
  if (!base) throw new Error(`no empty-window result "${name}": run \`pnpm perf:baseline\``)
  return base.value + added
}

/** Keeps a result for `target/perf-results.json`, and prints it. */
export function record(result: Result): void {
  const results = [...readResults(BASELINE).filter((old) => old.name !== result.name), result]
  mkdirSync(dirname(RESULTS_FILE), { recursive: true })
  writeFileSync(RESULTS_FILE, JSON.stringify(results, null, 2))
  const { name, value, unit, budget } = result
  const verdict =
    budget === undefined
      ? ''
      : ` (budget ${budget.toFixed(1)} ${unit}) ${value <= budget ? 'ok' : 'OVER BUDGET'}`
  console.log(`PERF ${name}: ${value.toFixed(1)} ${unit}${verdict}`)
}

/** Forgets the results of an earlier run. */
export function clearResults(): void {
  writeFileSync(RESULTS_FILE, '[]')
}

/**
 * Milliseconds from starting `program` until it says that its page has loaded,
 * then ends it. Its WebKit processes end with it.
 */
function timeStart(program: string, env: Record<string, string>): Promise<number> {
  return new Promise((resolve, reject) => {
    const started = performance.now()
    const child = spawn(program, [], { env: { ...process.env, ...env }, stdio: 'pipe' })
    const timeout = setTimeout(() => {
      child.kill()
      reject(new Error(`${program} didn't load its page in ${START_TIMEOUT_MS} ms`))
    }, START_TIMEOUT_MS)
    let output = ''
    const read = (chunk: Buffer) => {
      if (output.includes(PAGE_LOADED)) return
      output += chunk.toString()
      if (!output.includes(PAGE_LOADED)) return
      const ms = performance.now() - started
      clearTimeout(timeout)
      child.once('exit', () => resolve(ms))
      child.kill()
    }
    child.stdout.on('data', read)
    child.stderr.on('data', read)
    child.once('error', reject)
  })
}

/**
 * The start time of `program` (the middle of a few starts), measured alone: with
 * the test runner starting at the same time, the start takes ~0.8 s longer on the
 * user's laptop (12.15b).
 */
export async function startMs(program: string, env: Record<string, string>): Promise<number> {
  const times: number[] = []
  for (let run = 0; run < START_RUNS; run++) {
    times.push(await timeStart(program, env))
    await new Promise((resolve) => setTimeout(resolve, BETWEEN_STARTS_MS))
  }
  return median(times)
}

/** The newest process started from `program` (its full path). */
export function newestProcess(program: string): number {
  return Number(execFileSync('pgrep', ['-n', '-f', program], { encoding: 'utf8' }).trim())
}

/** When `pid` started, in milliseconds since 1970 (10 ms steps on Linux). */
export function processStartMs(pid: number): number {
  const stat = readFileSync(`/proc/${pid}/stat`, 'utf8')
  // Fields after the name, which may contain spaces: the 22nd field is the 20th here.
  const ticks = Number(stat.slice(stat.lastIndexOf(')') + 2).split(' ')[19])
  const boot = Number(/^btime (\d+)$/m.exec(readFileSync('/proc/stat', 'utf8'))?.[1])
  const perSecond = Number(execFileSync('getconf', ['CLK_TCK'], { encoding: 'utf8' }).trim())
  return boot * MS_PER_S + (ticks * MS_PER_S) / perSecond
}

/** The child processes of `pid`, and theirs. */
function descendants(pid: number): number[] {
  let direct: number[] = []
  try {
    const text = execFileSync('pgrep', ['-P', String(pid)], { encoding: 'utf8' })
    direct = text.split('\n').filter(Boolean).map(Number)
  } catch {
    // No children (`pgrep` exits with 1).
  }
  return direct.flatMap((child) => [child, ...descendants(child)])
}

/** The program name of `pid` (`comm`). */
const programName = (pid: number) => readFileSync(`/proc/${pid}/comm`, 'utf8').trim()

/** Proportional memory (shared pages split between their users) of `pid`, in MB. */
function pssMb(pid: number): number {
  const rollup = readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8')
  const kb = Number(/^Pss:\s+(\d+) kB$/m.exec(rollup)?.[1] ?? 0)
  return kb / KB_PER_MB
}

/**
 * Memory of the app: its own process and its WebKit processes (the page, the
 * network). Shells and programs in the terminals are not the app's.
 */
export function appMemoryMb(pid: number): number {
  const webkit = descendants(pid).filter((child) => programName(child).startsWith('WebKit'))
  return [pid, ...webkit].reduce((sum, each) => sum + pssMb(each), 0)
}

/** `bytes` as MB, for messages. */
export const asMb = (bytes: number) => bytes / BYTES_PER_KB / KB_PER_MB

/** Measures the echo without a terminal app (tech-spec §8 "added"). */
const NATIVE_ECHO_SCRIPT = fileURLToPath(new URL('./native-echo.py', import.meta.url))

/**
 * Key press → echo in a pty without any terminal app, in ms per key: the user's
 * shell started like the app starts it, with the app's variables (`env`).
 */
export function nativeEchoMs(samples: number, env: Record<string, string>, cwd: string): number[] {
  const output = execFileSync('python3', ['-I', NATIVE_ECHO_SCRIPT, String(samples)], {
    encoding: 'utf8',
    env: { ...process.env, ...env },
    cwd,
  })
  return JSON.parse(output) as number[]
}
