/**
 * The terminal that app commands (copy, paste, find) act on. The terminal feature
 * registers itself here, so `lib/commands` never imports feature internals.
 * Phase 03 (tabs) switches it when the active tab changes.
 */
export interface TerminalActions {
  /** Copy the selection to the clipboard (does nothing without a selection). */
  copy(): void
  /** Paste clipboard text (may ask first, ui-spec §5.15). */
  paste(): void
  /** Open the find bar. */
  find(): void
  /** Give the keyboard focus to the terminal. */
  focus(): void
}

export class ActiveTerminalStore {
  // Raw: a deep proxy would break the identity check in `set`'s undo.
  current = $state.raw<TerminalActions | null>(null)

  /** Make `actions` the active terminal. Returns a function that undoes it. */
  set(actions: TerminalActions): () => void {
    this.current = actions
    return () => {
      if (this.current === actions) this.current = null
    }
  }
}

export const activeTerminal = new ActiveTerminalStore()
