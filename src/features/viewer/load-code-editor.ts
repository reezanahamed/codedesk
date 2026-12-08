/**
 * CodeMirror is a big part of the page's code: it loads in its own chunk, not
 * with the app (start time, 12.15b). The first opened file loads it, or the app
 * loads it ahead in the background once the start is done.
 */
export const loadCodeEditor = () => import('./code-editor')

/** Text of the hidden warm-up view: a few lines, no syntax colors. */
const WARM_UP_TEXT = Array.from({ length: 50 }, (_, line) => `line ${line + 1}`).join('\n')
/** Out of sight, but laid out like the viewer, so CodeMirror does its full first draw. */
const WARM_UP_STYLE = 'position:fixed;left:-10000px;top:0;width:600px;height:400px'

/**
 * Loads CodeMirror and draws one hidden view: the first real file then opens
 * about twice as fast (the engine has compiled CodeMirror's code and its styles
 * are in the page; 12.15d). For a quiet moment after the start.
 */
export async function warmUpCodeEditor(): Promise<void> {
  const { CodeEditor } = await loadCodeEditor()
  const host = document.createElement('div')
  host.style.cssText = WARM_UP_STYLE
  host.setAttribute('aria-hidden', 'true')
  document.body.append(host)
  try {
    const view = new CodeEditor(host, {
      path: 'warm-up.txt',
      text: WARM_UP_TEXT,
      topLine: 1,
      onTopLine: () => {},
    })
    // After one frame, when it has been drawn.
    await new Promise((resolve) => requestAnimationFrame(resolve))
    view.destroy()
  } finally {
    host.remove()
  }
}
