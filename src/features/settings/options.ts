import { SCROLLBACK_CHOICES } from '../../lib/constants'
import type { SettingsChoices } from '../../lib/ipc/settings'
import { folderName } from '../../lib/utils/paths'

/** One entry of a Select. */
export interface Option<T> {
  value: T
  label: string
}

/** A value set by hand in the file stays pickable even if no list has it. */
function withCurrent<T>(options: Option<T>[], current: T, label: string): Option<T>[] {
  return options.some((option) => option.value === current)
    ? options
    : [{ value: current, label }, ...options]
}

/** Installed monospace fonts; before they are known, only the one in use. */
export function fontOptions(fonts: readonly string[], current: string): Option<string>[] {
  const options = fonts.map((font) => ({ value: font, label: font }))
  return withCurrent(options, current, current)
}

/** "10,000 lines" etc. */
export function scrollbackOptions(current: number): Option<number>[] {
  const options = SCROLLBACK_CHOICES.map((lines) => ({ value: lines, label: linesLabel(lines) }))
  return withCurrent<number>(options, current, linesLabel(current)).sort(
    (a, b) => a.value - b.value,
  )
}

function linesLabel(lines: number): string {
  return `${lines.toLocaleString('en-US')} lines`
}

/** "Login shell (zsh)" first (empty value), then the shells of `/etc/shells`. */
export function shellOptions(choices: SettingsChoices | null, current: string): Option<string>[] {
  const login = choices?.loginShell ? folderName(choices.loginShell) : null
  const options = [
    { value: '', label: login ? `Login shell (${login})` : 'Login shell' },
    ...(choices?.shells ?? []).map((shell) => ({
      value: shell.path,
      label: `${shell.name}  ${shell.path}`,
    })),
  ]
  return withCurrent(options, current, current)
}

/** "Found on this computer: bash, zsh, fish". */
export function shellsHint(choices: SettingsChoices | null): string {
  const names = [...new Set((choices?.shells ?? []).map((shell) => shell.name))]
  return names.length > 0
    ? `For new tabs on this computer. Found: ${names.join(', ')}`
    : 'For new tabs on this computer'
}
