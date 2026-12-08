import {
  DEFAULT_SETTINGS,
  settingsGet,
  settingsSet,
  type SettingKey,
  type Settings,
  type SettingsSnapshot,
  type SettingsWarning,
  type SettingValue,
} from '../ipc/settings'
import type { AppError } from '../ipc/types'
import { describeSettingsWarnings } from './settings-warnings'

/**
 * The user's settings (`settings.json`). Changes show at once; they are saved
 * one after the other, so quick clicks (font size + + +) end with the last one.
 */
export class SettingsStore {
  /** Defaults until `load` is done. */
  value = $state.raw<Settings>(DEFAULT_SETTINGS)
  /** The file, for "Open settings file"; null until loaded. */
  path = $state<string | null>(null)
  /** Problems in the file on disk now. */
  warnings = $state.raw<SettingsWarning[]>([])
  /** Reading or saving failed; the app shows it as a toast. */
  onError: (title: string, error: AppError) => void = () => {}
  /** The file has (new) problems; the app shows them as a toast. */
  onWarnings: (detail: string) => void = () => {}

  #saving: Promise<void> = Promise.resolve()
  #pending = 0
  /** The problems last shown, so the same ones don't pop up again. */
  #shown = ''

  async load(): Promise<void> {
    try {
      this.apply(await settingsGet())
    } catch (error) {
      this.onError("Couldn't read the settings", error as AppError)
    }
  }

  /** From `settings_get`, `settings_set` or `settings://changed`. */
  apply(snapshot: SettingsSnapshot): void {
    // While changes are being saved the screen already shows the newest one.
    if (this.#pending === 0) this.value = snapshot.settings
    this.path = snapshot.path
    this.#setWarnings(snapshot.warnings)
  }

  /** Change one setting. Resolves when it is saved (or failed: shown as a toast). */
  set<K extends SettingKey>(key: K, value: SettingValue<K>): Promise<void> {
    this.value = withSetting(this.value, key, value)
    this.#pending++
    this.#saving = this.#saving.then(async () => {
      try {
        const snapshot = await settingsSet(key, value)
        this.#pending--
        this.apply(snapshot)
      } catch (error) {
        this.#pending--
        this.onError("Couldn't change the setting", error as AppError)
        // Show what is really in use again.
        if (this.#pending === 0) await this.load()
      }
    })
    return this.#saving
  }

  #setWarnings(warnings: SettingsWarning[]): void {
    this.warnings = warnings
    const text = describeSettingsWarnings(warnings)
    if (text && text !== this.#shown) this.onWarnings(text)
    this.#shown = text
  }
}

/** `settings` with `key` (`section.name`) set to `value`. */
export function withSetting<K extends SettingKey>(
  settings: Settings,
  key: K,
  value: SettingValue<K>,
): Settings {
  const [section, name] = key.split('.') as [keyof Settings, string]
  return { ...settings, [section]: { ...settings[section], [name]: value } }
}

export const settings = new SettingsStore()
