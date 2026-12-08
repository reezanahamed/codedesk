import { call } from './invoke'

/** Rust command names for the `config` domain (src-tauri/src/commands/config.rs). */
export const CONFIG_COMMANDS = {
  get: 'config_get',
  set: 'config_set',
} as const

/**
 * The stored value for `key`, or `null` if none. Returns `unknown` on purpose:
 * the file can be edited or come from an older version, so callers must check it.
 */
export function configGet(key: string): Promise<unknown> {
  return call<unknown>(CONFIG_COMMANDS.get, { key })
}

/** Save `value` (any JSON) under `key`. */
export function configSet(key: string, value: unknown): Promise<void> {
  return call<void>(CONFIG_COMMANDS.set, { key, value })
}
