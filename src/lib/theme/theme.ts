import type { Accent } from '../ipc/settings'

/**
 * Typed mirror of the design tokens in tokens.css.
 * Values live only in tokens.css; this file lists the names so TypeScript code
 * (e.g. the terminal renderer, which needs real color strings) can read them safely.
 * `theme.test.ts` fails if this list and tokens.css drift apart.
 */

export const TOKEN_NAMES = [
  // Colors
  'bg-base',
  'bg-panel',
  'bg-viewer',
  'bg-hover',
  'bg-selected',
  'bg-menu',
  'border',
  'border-strong',
  'guide',
  'text',
  'text-muted',
  'text-dim',
  'dir',
  'success',
  'warning',
  'danger',
  'dot-off',
  'overlay',
  'bg-raised',
  'bg-banner',
  'bg-warning',
  'border-warning',
  'bg-danger',
  'border-danger',
  'terminal-cursor',
  'terminal-cursor-text',
  'terminal-selection',
  'terminal-selection-inactive',
  'terminal-find-match',
  'terminal-find-active',
  'ansi-black',
  'ansi-red',
  'ansi-green',
  'ansi-yellow',
  'ansi-blue',
  'ansi-magenta',
  'ansi-cyan',
  'ansi-white',
  'ansi-bright-black',
  'ansi-bright-red',
  'ansi-bright-green',
  'ansi-bright-yellow',
  'ansi-bright-blue',
  'ansi-bright-magenta',
  'ansi-bright-cyan',
  'ansi-bright-white',
  'syntax-keyword',
  'syntax-string',
  'syntax-number',
  'syntax-function',
  'syntax-type',
  'syntax-tag',
  'syntax-comment',
  'syntax-punctuation',
  'viewer-target-line',
  'checker-dark',
  'checker-light',
  'accent-orange',
  'accent-orange-hover',
  'accent-amber',
  'accent-amber-hover',
  'accent-blue',
  'accent-blue-hover',
  'accent-green',
  'accent-green-hover',
  'accent-orange-selection',
  'accent-amber-selection',
  'accent-blue-selection',
  'accent-green-selection',
  'accent',
  'accent-hover',
  'accent-selection',
  'focus-ring',
  'text-on-accent',
  'context-messages',
  'context-tools',
  'context-mcp',
  'context-skills',
  'context-prompt',
  'context-memory',
  'context-other',
  'context-buffer',
  'context-free',
  // Typography
  'font-mono',
  'font-ui',
  'font-size-2xs',
  'font-size-xs',
  'font-size-sm',
  'font-size-md',
  'font-size-code',
  'font-size-base',
  'font-size-lg',
  'font-size-display',
  'font-size-title',
  'font-weight-normal',
  'font-weight-medium',
  'letter-spacing-tight',
  'font-weight-semibold',
  'terminal-font-size',
  'terminal-line-height',
  'file-row-font-size',
  'file-row-height',
  'viewer-font-size',
  'viewer-line-height',
  'tab-font-size',
  'ui-font-size',
  'dialog-title-font-size',
  'dialog-title-font-weight',
  // Spacing
  'space-2',
  'space-4',
  'space-6',
  'space-8',
  'space-10',
  'space-12',
  'space-14',
  'space-16',
  'space-18',
  'space-22',
  'space-28',
  'space-48',
  // Layout regions
  'titlebar-height',
  'activity-width',
  'tabbar-height',
  'statusbar-height',
  'panel-header-height',
  'viewer-header-height',
  'usage-header-height',
  'terminal-padding-y',
  'terminal-padding-x',
  'find-input-width',
  'port-input-width',
  'line-number-width',
  'image-frame-min',
  'checker-size',
  'splitter-hit-width',
  // Control sizes
  'control-xs',
  'control-sm',
  'control-md',
  'control-lg',
  'control-xl',
  'button-height-sm',
  'button-height-md',
  'window-button-width',
  'tab-new-width',
  'icon-xs',
  'icon-sm',
  'icon-md',
  'icon-lg',
  'icon-xl',
  'icon-2xl',
  'dot-size',
  'dot-size-md',
  'dot-size-lg',
  'dot-size-xl',
  'brand-mark-size-sm',
  'brand-mark-size-lg',
  'usage-bar-height',
  'usage-label-width',
  'context-meter-width',
  'context-bar-height',
  'context-swatch-size',
  'context-percent-width',
  'agent-row-height',
  'agent-name-width',
  'welcome-tile-size',
  'settings-nav-width',
  'settings-control-height',
  'settings-title-font-size',
  'settings-nav-title-font-size',
  'settings-label-font-size',
  'switch-width',
  'switch-height',
  'switch-knob-size',
  'stepper-button-width',
  'stepper-value-width',
  'swatch-size',
  // Floating surfaces
  'popup-width',
  'session-popup-width',
  'session-popup-offset-right',
  'session-popup-offset-bottom',
  'popup-offset-right',
  'popup-offset-bottom',
  'menu-width',
  'menu-item-height',
  'menu-item-height-sm',
  'dialog-min-width',
  'dialog-list-max-height',
  'picker-width',
  'picker-input-height',
  'dialog-row-height',
  'picker-row-height',
  'picker-list-max-height',
  'dialog-max-width',
  'welcome-width',
  'tooltip-max-width',
  'tooltip-delay',
  'z-splitter',
  'z-menu',
  'z-popup',
  'z-dialog',
  'z-tooltip',
  // Radius
  'radius-sm',
  'radius-md',
  'radius-lg',
  'radius-round',
  // Borders & focus
  'border-width',
  'focus-ring-width',
  // Motion
  'dur-fast',
  // Drag
  'drag-opacity',
  'offline-opacity',
] as const

/** Name of a design token, without the leading `--`. */
export type TokenName = (typeof TOKEN_NAMES)[number]

/** Accent colors the user can pick in Settings → Look (ui-spec §4), in swatch order. */
export const ACCENT_PRESETS = [
  'orange',
  'amber',
  'blue',
  'green',
] as const satisfies readonly Accent[]
export type AccentPreset = (typeof ACCENT_PRESETS)[number]
export const DEFAULT_ACCENT: AccentPreset = 'orange'

/** Swatch names (Settings → Look). */
export const ACCENT_LABELS: Record<AccentPreset, string> = {
  orange: 'Orange',
  amber: 'Amber',
  blue: 'Blue',
  green: 'Green',
}

/**
 * Make `preset` the accent. Set on `:root` itself (not `body`): tokens built
 * from `--accent` there (`--focus-ring`…) must see it.
 */
export function applyAccent(
  preset: AccentPreset,
  element: HTMLElement = document.documentElement,
): void {
  element.style.setProperty('--accent', cssVar(`accent-${preset}`))
  element.style.setProperty('--accent-hover', cssVar(`accent-${preset}-hover`))
  element.style.setProperty('--accent-selection', cssVar(`accent-${preset}-selection`))
}

/** `var(--name)` for inline styles built in TypeScript. */
export function cssVar(name: TokenName): string {
  return `var(--${name})`
}

/** Resolved value of a token (e.g. `#141413`) as the browser computes it. */
export function readToken(name: TokenName, element: Element = document.documentElement): string {
  return getComputedStyle(element).getPropertyValue(`--${name}`).trim()
}

/** A size token in px as a number (e.g. `--file-row-height` → 24); 0 if it isn't a px value. */
export function readTokenPx(name: TokenName, element: Element = document.documentElement): number {
  const value = Number.parseFloat(readToken(name, element))
  return Number.isFinite(value) ? value : 0
}
