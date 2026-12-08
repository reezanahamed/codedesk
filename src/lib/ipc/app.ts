import { call } from './invoke'

/** Rust command names for the `app` domain (src-tauri/src/commands/app.rs). */
export const APP_COMMANDS = {
  version: 'app_version',
  homeDir: 'app_home_dir',
} as const

/** The app's version string, e.g. `0.1.0`. */
export function appVersion(): Promise<string> {
  return call<string>(APP_COMMANDS.version)
}

/** The user's home folder (for showing paths as `~/…`). */
export function appHomeDir(): Promise<string> {
  return call<string>(APP_COMMANDS.homeDir)
}
