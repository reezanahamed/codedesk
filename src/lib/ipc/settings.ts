import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'

/** Rust command names for the `settings` domain (src-tauri/src/commands/settings.rs). */
export const SETTINGS_COMMANDS = {
  get: 'settings_get',
  set: 'settings_set',
  choices: 'settings_choices',
  openFile: 'settings_open_file',
} as const

/** Event (src-tauri/src/events.rs): the settings changed, in the app or in the file. */
export const SETTINGS_CHANGED_EVENT = 'settings://changed'

/** Rust: `core_config::settings::CursorStyle`. */
export type CursorStyle = 'block' | 'bar' | 'underline'
/** Rust: `core_config::HelperPolicy`. */
export type HelperPolicy = 'ask' | 'always' | 'never'
/** Rust: `core_config::settings::Accent`. The colors live in the theme. */
export type Accent = 'orange' | 'amber' | 'blue' | 'green'

/** All settings, as in `settings.json` (Rust: `core_config::Settings`). */
export interface Settings {
  terminal: {
    /** px; also the file list and viewer. Limits: `SETTINGS_LIMITS`. */
    fontSize: number
    fontFamily: string
    cursorStyle: CursorStyle
    /** Lines each tab keeps for scrolling back. */
    scrollback: number
    /** WebGL when it works; false = always the DOM renderer. */
    gpu: boolean
    pasteWarning: boolean
  }
  shell: {
    /** Absolute path; empty = the login shell. */
    defaultShell: string
    newTabSameFolder: boolean
  }
  notifications: { popup: boolean; system: boolean; sound: boolean }
  agents: { usagePanel: boolean; codexUsage: boolean }
  ssh: { helperPolicy: HelperPolicy }
  look: { accent: Accent }
}

/** A setting's name as in the file: `section.key`. */
export type SettingKey = {
  [S in keyof Settings]: `${S}.${keyof Settings[S] & string}`
}[keyof Settings]

/** The type of the setting `K`. */
export type SettingValue<K extends SettingKey> = K extends `${infer S}.${infer N}`
  ? S extends keyof Settings
    ? N extends keyof Settings[S]
      ? Settings[S][N]
      : never
    : never
  : never

/** Rust: `core_config::settings::WarningKind`. */
export type SettingsWarningKind = 'brokenFile' | 'invalidValue' | 'unknownSetting' | 'newerVersion'

/** Something in the file that was not used as written (Rust: `SettingsWarning`). */
export interface SettingsWarning {
  kind: SettingsWarningKind
  /** `section.key`, a section or `version`; null = the whole file. */
  key: string | null
}

/** Rust: `core_config::SettingsSnapshot`. */
export interface SettingsSnapshot {
  settings: Settings
  /** Problems in the file on disk now; empty when it is fine. */
  warnings: SettingsWarning[]
  /** The file, for "Open settings file". */
  path: string
}

/** One shell of `/etc/shells` (Rust: `core_config::settings::ShellChoice`). */
export interface ShellChoice {
  name: string
  path: string
}

/** What the Select controls offer (Rust: `core_config::settings::SettingsChoices`). */
export interface SettingsChoices {
  /** The bundled font first, then the installed monospace fonts. */
  fonts: string[]
  shells: ShellChoice[]
  /** `$SHELL`: used while `defaultShell` is empty. */
  loginShell: string | null
}

/**
 * Mirror of `core_config::settings` constants (Rust checks them again; a value
 * outside is refused there).
 */
export const SETTINGS_LIMITS = {
  fontSizeMin: 10,
  fontSizeMax: 24,
  scrollbackMin: 100,
  scrollbackMax: 100_000,
} as const

/** Mirror of `Settings::default()`: used until the real settings are loaded. */
export const DEFAULT_SETTINGS: Settings = {
  terminal: {
    fontSize: 13,
    fontFamily: 'JetBrains Mono',
    cursorStyle: 'block',
    scrollback: 10_000,
    gpu: true,
    pasteWarning: true,
  },
  shell: { defaultShell: '', newTabSameFolder: true },
  notifications: { popup: true, system: true, sound: false },
  agents: { usagePanel: true, codexUsage: true },
  ssh: { helperPolicy: 'ask' },
  look: { accent: 'orange' },
}

/** The settings, the file's problems and its path. */
export function settingsGet(): Promise<SettingsSnapshot> {
  return call<SettingsSnapshot>(SETTINGS_COMMANDS.get)
}

/** Change one setting and save the file. Rejects (and changes nothing) for a bad value. */
export function settingsSet<K extends SettingKey>(
  key: K,
  value: SettingValue<K>,
): Promise<SettingsSnapshot> {
  return call<SettingsSnapshot>(SETTINGS_COMMANDS.set, { key, value })
}

/** Listen for changed settings. Resolves to a function that stops listening. */
export function onSettingsChanged(
  handler: (snapshot: SettingsSnapshot) => void,
): Promise<() => void> {
  return guard(() =>
    listen<SettingsSnapshot>(SETTINGS_CHANGED_EVENT, (event) => handler(event.payload)),
  )
}

/** Installed monospace fonts and shells. Runs `fc-list`: ask once per page. */
export function settingsChoices(): Promise<SettingsChoices> {
  return call<SettingsChoices>(SETTINGS_COMMANDS.choices)
}

/** Open `settings.json` in the system's default app for it. */
export function settingsOpenFile(): Promise<void> {
  return call<void>(SETTINGS_COMMANDS.openFile)
}
