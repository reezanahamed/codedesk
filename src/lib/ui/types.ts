/** Prop types shared by the UI primitives. */

/** Where a tooltip appears, and how it lines up with its trigger. */
export type TooltipPlacement = 'top' | 'bottom' | 'left' | 'right'
export type TooltipAlign = 'start' | 'center' | 'end'

/** Icon button size presets from the mockups. */
export type IconButtonSize = 'activity' | 'window' | 'panel' | 'header' | 'tab'

/** ui-spec §5.10: secondary (bordered), primary (accent fill), danger (danger fill); subtle = quiet border. */
export type ButtonVariant = 'secondary' | 'primary' | 'danger' | 'subtle'
export type ButtonSize = 'sm' | 'md'

/** Color roles for dots (agent states ui-spec §5.5, host states §5.8). */
export type DotTone = 'accent' | 'warning' | 'muted' | 'danger' | 'success' | 'off'
export type DotSize = 'sm' | 'md' | 'lg' | 'xl'

/** Git markers next to file names (ui-spec §5.3). Defined with the Rust twin in `ipc/git.ts`. */
export type { GitMark } from '../ipc/git'

/** One tab in the `Tabs` primitive. */
export interface TabItem {
  id: string
  label: string
  dot?: DotTone
  /** Word for the dot's meaning (screen readers + tooltip). */
  dotLabel?: string
  /** Extra tooltip lines (e.g. the full folder path). */
  details?: string
  /** Can't be renamed or dragged (e.g. the settings tab). */
  fixed?: boolean
}

/** Find bar action: next / previous match, or `typing` (text changed). */
export type FindDirection = 'next' | 'previous' | 'typing'

/** Find result counts (`index` is 0-based; -1 = too many to count). */
export interface FindResults {
  index: number
  count: number
}
