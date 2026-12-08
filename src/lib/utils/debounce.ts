/** A function that runs `fn` once, `waitMs` after the last call. `flush` runs it now. */
export interface Debounced<Args extends unknown[]> {
  (...args: Args): void
  /** Run a pending call immediately (e.g. before the window closes). */
  flush(): void
  /** Drop a pending call. */
  cancel(): void
}

export function debounce<Args extends unknown[]>(
  fn: (...args: Args) => void,
  waitMs: number,
): Debounced<Args> {
  let timer: ReturnType<typeof setTimeout> | undefined
  let pending: Args | undefined

  const run = () => {
    timer = undefined
    if (!pending) return
    const args = pending
    pending = undefined
    fn(...args)
  }

  const debounced = (...args: Args) => {
    pending = args
    if (timer !== undefined) clearTimeout(timer)
    timer = setTimeout(run, waitMs)
  }
  debounced.flush = () => {
    if (timer !== undefined) clearTimeout(timer)
    run()
  }
  debounced.cancel = () => {
    if (timer !== undefined) clearTimeout(timer)
    timer = undefined
    pending = undefined
  }
  return debounced
}
