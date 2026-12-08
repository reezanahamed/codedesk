import { invoke } from '@tauri-apps/api/core'
import type { AppError } from './types'

/** Code used when a command fails with something that is not an `AppError`. */
export const UNKNOWN_ERROR_CODE = 'unknown'

/** Narrow an unknown rejection value to our `AppError` shape. */
export function isAppError(value: unknown): value is AppError {
  if (typeof value !== 'object' || value === null) return false
  const record = value as Record<string, unknown>
  return typeof record.code === 'string' && typeof record.message === 'string'
}

/** Turn whatever a failed `invoke` threw into an `AppError`. */
export function toAppError(value: unknown): AppError {
  if (isAppError(value)) return value
  if (value instanceof Error) return { code: UNKNOWN_ERROR_CODE, message: value.message }
  return { code: UNKNOWN_ERROR_CODE, message: String(value) }
}

/**
 * Call a Rust command. On failure it always rejects with an `AppError`, so callers
 * (and the toast helper) only need to handle one error shape.
 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    throw toAppError(error)
  }
}

/**
 * Run any Tauri API call (window, plugins…) so that it, too, only ever rejects
 * with an `AppError`.
 */
export async function guard<T>(action: () => Promise<T>): Promise<T> {
  try {
    return await action()
  } catch (error) {
    throw toAppError(error)
  }
}
