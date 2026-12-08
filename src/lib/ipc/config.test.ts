import { invoke } from '@tauri-apps/api/core'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CONFIG_COMMANDS, configGet, configSet } from './config'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const invokeMock = vi.mocked(invoke)

describe('ipc/config', () => {
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('configGet passes the key and returns the raw value', async () => {
    invokeMock.mockResolvedValue({ a: 1 })
    await expect(configGet('layout')).resolves.toEqual({ a: 1 })
    expect(invokeMock).toHaveBeenCalledWith(CONFIG_COMMANDS.get, { key: 'layout' })
  })

  it('configSet passes key and value', async () => {
    invokeMock.mockResolvedValue(null)
    await configSet('layout', { b: 2 })
    expect(invokeMock).toHaveBeenCalledWith(CONFIG_COMMANDS.set, { key: 'layout', value: { b: 2 } })
  })
})
