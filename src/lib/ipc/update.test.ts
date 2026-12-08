import { invoke } from '@tauri-apps/api/core'
import { beforeEach, expect, it, vi } from 'vitest'
import { UPDATE_COMMANDS, updateCheck, updateInstall } from './update'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const invokeMock = vi.mocked(invoke)

beforeEach(() => invokeMock.mockReset())

it('updateCheck returns the downloaded version or null', async () => {
  invokeMock.mockResolvedValueOnce({ version: '1.0.0', notes: null })
  await expect(updateCheck()).resolves.toEqual({ version: '1.0.0', notes: null })
  invokeMock.mockResolvedValueOnce(null)
  await expect(updateCheck()).resolves.toBeNull()
  expect(invokeMock).toHaveBeenCalledWith(UPDATE_COMMANDS.check, undefined)
})

it('updateInstall calls update_install and passes errors through', async () => {
  const error = { code: 'update', message: 'No update has been downloaded yet' }
  invokeMock.mockRejectedValueOnce(error)
  await expect(updateInstall()).rejects.toEqual(error)
  expect(invokeMock).toHaveBeenCalledWith(UPDATE_COMMANDS.install, undefined)
})
