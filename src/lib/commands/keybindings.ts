/**
 * Keyboard shortcuts as text ("Ctrl+Shift+B") ↔ a spec that matches a KeyboardEvent.
 * Matching uses `event.code` (the physical key), so Shift doesn't change the key
 * (Shift+\ is still "Backslash") and other keyboard layouts behave the same.
 */

export interface ShortcutSpec {
  ctrl: boolean
  shift: boolean
  alt: boolean
  meta: boolean
  /** `KeyboardEvent.code`, e.g. `KeyB`, `Backslash`, `Digit1`. */
  code: string
}

/** Key names in shortcut text that don't follow the letter/digit pattern. */
const KEY_CODES: Record<string, string> = {
  '\\': 'Backslash',
  ',': 'Comma',
  '.': 'Period',
  '/': 'Slash',
  '[': 'BracketLeft',
  ']': 'BracketRight',
  '-': 'Minus',
  '=': 'Equal',
  Tab: 'Tab',
  Enter: 'Enter',
  Escape: 'Escape',
  Space: 'Space',
}

/** Plain `Ctrl+<key>` belongs to terminal programs (ui-spec §6, decision #50). */
const TERMINAL_CTRL_CODES = new Set(['Backslash', 'BracketLeft', 'BracketRight', 'Space'])

function keyToCode(key: string): string {
  if (/^[A-Za-z]$/.test(key)) return `Key${key.toUpperCase()}`
  if (/^[0-9]$/.test(key)) return `Digit${key}`
  const code = KEY_CODES[key]
  if (!code) throw new Error(`Unknown key in shortcut: "${key}"`)
  return code
}

/** Parse "Ctrl+Shift+B". The last part is the key; `+` itself is not supported. */
export function parseShortcut(text: string): ShortcutSpec {
  const parts = text.split('+')
  const key = parts.pop()
  if (!key) throw new Error(`Empty shortcut: "${text}"`)
  const spec: ShortcutSpec = {
    ctrl: false,
    shift: false,
    alt: false,
    meta: false,
    code: keyToCode(key),
  }
  for (const mod of parts) {
    if (mod === 'Ctrl') spec.ctrl = true
    else if (mod === 'Shift') spec.shift = true
    else if (mod === 'Alt') spec.alt = true
    else if (mod === 'Meta') spec.meta = true
    else throw new Error(`Unknown modifier in shortcut: "${mod}"`)
  }
  return spec
}

/** Does this key event press exactly this shortcut (no extra modifiers)? */
export function matchesShortcut(spec: ShortcutSpec, event: KeyboardEvent): boolean {
  return (
    event.code === spec.code &&
    event.ctrlKey === spec.ctrl &&
    event.shiftKey === spec.shift &&
    event.altKey === spec.alt &&
    event.metaKey === spec.meta
  )
}

/**
 * App shortcuts must never take a key a terminal program needs: no plain
 * `Ctrl+letter` (nano, readline, tmux) and no plain `Ctrl+\` (quit signal).
 */
export function isAllowedAppShortcut(spec: ShortcutSpec): boolean {
  const plainCtrl = spec.ctrl && !spec.shift && !spec.alt && !spec.meta
  if (!plainCtrl) return true
  return !spec.code.startsWith('Key') && !TERMINAL_CTRL_CODES.has(spec.code)
}

/** Same shortcut (used to stop two commands from sharing one). */
export function sameShortcut(a: ShortcutSpec, b: ShortcutSpec): boolean {
  return (
    a.code === b.code &&
    a.ctrl === b.ctrl &&
    a.shift === b.shift &&
    a.alt === b.alt &&
    a.meta === b.meta
  )
}
