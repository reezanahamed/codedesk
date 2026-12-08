import { invoke } from '@tauri-apps/api/core'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  FOLDERS_COMMANDS,
  foldersLast,
  foldersOpen,
  foldersRecent,
  foldersSetLast,
} from './folders'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const invokeMock = vi.mocked(invoke)

describe('ipc/folders', () => {
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('calls the folders_* commands with their arguments', async () => {
    invokeMock.mockResolvedValue([])
    await foldersRecent()
    expect(invokeMock).toHaveBeenLastCalledWith(FOLDERS_COMMANDS.recent, undefined)

    invokeMock.mockResolvedValue({ path: '/p', recent: [] })
    await expect(foldersOpen('/p/.')).resolves.toEqual({ path: '/p', recent: [] })
    expect(invokeMock).toHaveBeenLastCalledWith(FOLDERS_COMMANDS.open, { path: '/p/.' })

    invokeMock.mockResolvedValue(null)
    await expect(foldersLast()).resolves.toBeNull()
    expect(invokeMock).toHaveBeenLastCalledWith(FOLDERS_COMMANDS.last, undefined)

    invokeMock.mockResolvedValue(undefined)
    await foldersSetLast('/p')
    expect(invokeMock).toHaveBeenLastCalledWith(FOLDERS_COMMANDS.setLast, { path: '/p' })
  })

  it('passes a "not a folder" error through', async () => {
    const error = { code: 'config_not_a_folder', message: "the folder doesn't exist" }
    invokeMock.mockRejectedValue(error)
    await expect(foldersOpen('/gone')).rejects.toEqual(error)
  })
})
