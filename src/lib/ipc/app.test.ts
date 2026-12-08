import { invoke } from '@tauri-apps/api/core'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { APP_COMMANDS, appVersion } from './app'
import { UNKNOWN_ERROR_CODE } from './invoke'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const invokeMock = vi.mocked(invoke)

describe('ipc/app', () => {
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('appVersion calls the app_version command and returns its value', async () => {
    invokeMock.mockResolvedValue('0.1.0')
    await expect(appVersion()).resolves.toBe('0.1.0')
    expect(invokeMock).toHaveBeenCalledWith(APP_COMMANDS.version, undefined)
  })

  it('passes an AppError from Rust through unchanged', async () => {
    const error = { code: 'internal', message: 'boom' }
    invokeMock.mockRejectedValue(error)
    await expect(appVersion()).rejects.toEqual(error)
  })

  it('wraps a plain string rejection into an AppError', async () => {
    invokeMock.mockRejectedValue('Command app_version not found')
    await expect(appVersion()).rejects.toEqual({
      code: UNKNOWN_ERROR_CODE,
      message: 'Command app_version not found',
    })
  })
})
