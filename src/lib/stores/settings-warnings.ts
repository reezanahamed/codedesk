import type { SettingsWarning } from '../ipc/settings'

/** Title of the toast that lists problems in `settings.json`. */
export const SETTINGS_WARNING_TITLE = 'Problem in the settings file'

/** One line per problem, in plain words. */
export function describeSettingsWarnings(warnings: readonly SettingsWarning[]): string {
  return warnings.map(describeWarning).join('\n')
}

function describeWarning({ kind, key }: SettingsWarning): string {
  const name = key ?? 'settings.json'
  switch (kind) {
    case 'brokenFile':
      return "settings.json isn't valid JSON, so nothing in it is used."
    case 'invalidValue':
      return `${name}: this value isn't allowed, the default is used.`
    case 'unknownSetting':
      return `${name}: not a setting, ignored.`
    case 'newerVersion':
      return 'Written by a newer CodeDesk: only the settings this version knows are used.'
  }
}
