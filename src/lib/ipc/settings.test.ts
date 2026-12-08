import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  DEFAULT_SETTINGS,
  SETTINGS_CHANGED_EVENT,
  SETTINGS_COMMANDS,
  onSettingsChanged,
  settingsGet,
  settingsSet,
  type SettingsSnapshot,
} from './settings'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))
const invokeMock = vi.mocked(invoke)
const listenMock = vi.mocked(listen)

const snapshot: SettingsSnapshot = {
  settings: DEFAULT_SETTINGS,
  warnings: [],
  path: '/home/me/.config/aterminal/settings.json',
}

describe('ipc/settings', () => {
  beforeEach(() => {
    invokeMock.mockReset()
    listenMock.mockReset()
  })

  it('settingsGet returns the snapshot', async () => {
    invokeMock.mockResolvedValue(snapshot)
    await expect(settingsGet()).resolves.toEqual(snapshot)
    expect(invokeMock).toHaveBeenCalledWith(SETTINGS_COMMANDS.get, undefined)
  })

  it('settingsSet passes the key as in the file and the value', async () => {
    invokeMock.mockResolvedValue(snapshot)
    await settingsSet('terminal.fontSize', 15)
    expect(invokeMock).toHaveBeenCalledWith(SETTINGS_COMMANDS.set, {
      key: 'terminal.fontSize',
      value: 15,
    })
  })

  it('onSettingsChanged hands over the payload', async () => {
    const stop = vi.fn()
    listenMock.mockImplementation((_event, handler) => {
      ;(handler as (event: { payload: SettingsSnapshot }) => void)({ payload: snapshot })
      return Promise.resolve(stop)
    })
    const handler = vi.fn()
    await expect(onSettingsChanged(handler)).resolves.toBe(stop)
    expect(listenMock).toHaveBeenCalledWith(SETTINGS_CHANGED_EVENT, expect.any(Function))
    expect(handler).toHaveBeenCalledWith(snapshot)
  })
})
