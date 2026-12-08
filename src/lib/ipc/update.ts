import { call } from './invoke'

/** Rust command names for the `update` domain (src-tauri/src/commands/update.rs). */
export const UPDATE_COMMANDS = {
  check: 'update_check',
  install: 'update_install',
} as const

/** A newer version, already downloaded. */
export interface UpdateReady {
  version: string
  notes: string | null
}

/** Asks for a newer version and downloads it; `null`: this is the newest. */
export function updateCheck(): Promise<UpdateReady | null> {
  return call<UpdateReady | null>(UPDATE_COMMANDS.check)
}

/** Installs the downloaded update and restarts the app (doesn't return on success). */
export function updateInstall(): Promise<void> {
  return call<void>(UPDATE_COMMANDS.install)
}
