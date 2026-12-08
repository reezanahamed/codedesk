/** Timing inside the page for the speed tests (tech-spec §8). */
import { browser } from '@wdio/globals'

/** Milliseconds from a click until its change is on screen. */
export interface ClickTimes {
  total: number
  /** From the page mark `since` (its last one) to the same end; null without it. */
  sinceMark: number | null
}

export interface ClickOptions {
  /** A page mark set during the change: also time from it (`sinceMark`). */
  since?: string
  /** The change is there when an element matching `done` has this text. */
  doneText?: string
}

/**
 * In the page: clicks the first element matching `selector` whose text has `text`,
 * waits until `done` matches something (with `doneText`, if given), and measures
 * until the frame after that, when the change is on screen. WebDriver's own
 * delay doesn't count.
 */
export async function timeClick(
  selector: string,
  text: string,
  done: string,
  { since = '', doneText = '' }: ClickOptions = {},
): Promise<ClickTimes> {
  return await browser.execute(
    async (selector, text, done, since, doneText) => {
      const target = [...document.querySelectorAll<HTMLElement>(selector)].find((element) =>
        element.textContent?.includes(text),
      )
      if (!target) throw new Error(`nothing to click: ${selector} with ${text}`)
      const frame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve))
      const isDone = () =>
        [...document.querySelectorAll(done)].some((element) =>
          element.textContent?.includes(doneText),
        )
      performance.clearMarks(since)
      const started = performance.now()
      target.click()
      while (!isDone()) await frame()
      await frame()
      const ended = performance.now()
      const mark = performance.getEntriesByName(since, 'mark').at(-1)
      return { total: ended - started, sinceMark: mark ? ended - mark.startTime : null }
    },
    selector,
    text,
    done,
    since,
    doneText,
  )
}
