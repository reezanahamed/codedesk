import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  DEFAULT_SETTINGS,
  settingsGet,
  settingsSet,
  type Settings,
  type SettingsSnapshot,
} from '../ipc/settings'
import { describeSettingsWarnings, SETTINGS_WARNING_TITLE } from './settings-warnings'
import { SettingsStore, withSetting } from './settings.svelte'

vi.mock('../ipc/settings', async (original) => ({
  ...(await original<typeof import('../ipc/settings')>()),
  settingsGet: vi.fn(),
  settingsSet: vi.fn(),
}))
const getMock = vi.mocked(settingsGet)
const setMock = vi.mocked(settingsSet)

const PATH = '/cfg/settings.json'

function snap(settings: Settings, warnings: SettingsSnapshot['warnings'] = []): SettingsSnapshot {
  return { settings, warnings, path: PATH }
}

/** A promise the test resolves itself. */
function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

describe('SettingsStore', () => {
  beforeEach(() => {
    getMock.mockReset()
    setMock.mockReset()
  })

  it('has the defaults before loading, then the saved settings', async () => {
    const store = new SettingsStore()
    expect(store.value).toEqual(DEFAULT_SETTINGS)
    const saved = withSetting(DEFAULT_SETTINGS, 'look.accent', 'blue')
    getMock.mockResolvedValue(snap(saved))
    await store.load()
    expect(store.value.look.accent).toBe('blue')
    expect(store.path).toBe(PATH)
  })

  it('a failed load is reported and keeps the defaults', async () => {
    const store = new SettingsStore()
    store.onError = vi.fn()
    getMock.mockRejectedValue({ code: 'config_io', message: 'no' })
    await store.load()
    expect(store.onError).toHaveBeenCalledWith("Couldn't read the settings", {
      code: 'config_io',
      message: 'no',
    })
    expect(store.value).toEqual(DEFAULT_SETTINGS)
  })

  it('set shows the change at once and saves it', async () => {
    const store = new SettingsStore()
    const saving = deferred<SettingsSnapshot>()
    setMock.mockReturnValue(saving.promise)
    const done = store.set('terminal.fontSize', 16)
    expect(store.value.terminal.fontSize).toBe(16)
    saving.resolve(snap(withSetting(DEFAULT_SETTINGS, 'terminal.fontSize', 16)))
    await done
    expect(setMock).toHaveBeenCalledWith('terminal.fontSize', 16)
    expect(store.value.terminal.fontSize).toBe(16)
  })

  it('quick changes are saved in order and the last one stays', async () => {
    const store = new SettingsStore()
    const first = deferred<SettingsSnapshot>()
    setMock.mockReturnValueOnce(first.promise)
    setMock.mockResolvedValueOnce(snap(withSetting(DEFAULT_SETTINGS, 'terminal.fontSize', 15)))
    const a = store.set('terminal.fontSize', 14)
    const b = store.set('terminal.fontSize', 15)
    await vi.waitFor(() => expect(setMock).toHaveBeenCalledTimes(1))
    // The first answer (and its event) must not jump back to 14.
    store.apply(snap(withSetting(DEFAULT_SETTINGS, 'terminal.fontSize', 14)))
    first.resolve(snap(withSetting(DEFAULT_SETTINGS, 'terminal.fontSize', 14)))
    await a
    expect(store.value.terminal.fontSize).toBe(15)
    await b
    expect(setMock).toHaveBeenLastCalledWith('terminal.fontSize', 15)
    expect(store.value.terminal.fontSize).toBe(15)
  })

  it('a refused change is reported and the real settings come back', async () => {
    const store = new SettingsStore()
    store.onError = vi.fn()
    setMock.mockRejectedValue({ code: 'config_invalid_setting', message: 'bad' })
    getMock.mockResolvedValue(snap(DEFAULT_SETTINGS))
    await store.set('terminal.fontSize', 99)
    expect(store.onError).toHaveBeenCalledWith("Couldn't change the setting", {
      code: 'config_invalid_setting',
      message: 'bad',
    })
    expect(store.value.terminal.fontSize).toBe(DEFAULT_SETTINGS.terminal.fontSize)
  })

  it('a change in the file (event) applies', () => {
    const store = new SettingsStore()
    store.apply(snap(withSetting(DEFAULT_SETTINGS, 'notifications.sound', true)))
    expect(store.value.notifications.sound).toBe(true)
  })

  it('shows file problems once, and again after they were fixed', () => {
    const store = new SettingsStore()
    store.onWarnings = vi.fn()
    const broken = [{ kind: 'brokenFile' as const, key: null }]
    store.apply(snap(DEFAULT_SETTINGS, broken))
    store.apply(snap(DEFAULT_SETTINGS, broken))
    expect(store.onWarnings).toHaveBeenCalledTimes(1)
    expect(store.onWarnings).toHaveBeenCalledWith(describeSettingsWarnings(broken))
    expect(store.warnings).toEqual(broken)
    store.apply(snap(DEFAULT_SETTINGS))
    expect(store.warnings).toEqual([])
    store.apply(snap(DEFAULT_SETTINGS, broken))
    expect(store.onWarnings).toHaveBeenCalledTimes(2)
  })
})

describe('describeSettingsWarnings', () => {
  it('says each problem in plain words', () => {
    expect(SETTINGS_WARNING_TITLE).toBe('Problem in the settings file')
    expect(
      describeSettingsWarnings([
        { kind: 'brokenFile', key: null },
        { kind: 'invalidValue', key: 'terminal.fontSize' },
        { kind: 'unknownSetting', key: 'colors' },
        { kind: 'newerVersion', key: 'version' },
      ]).split('\n'),
    ).toEqual([
      "settings.json isn't valid JSON, so nothing in it is used.",
      "terminal.fontSize: this value isn't allowed, the default is used.",
      'colors: not a setting, ignored.',
      'Written by a newer CodeDesk: only the settings this version knows are used.',
    ])
  })
})

describe('withSetting', () => {
  it('changes only that setting and keeps the old object', () => {
    const changed = withSetting(DEFAULT_SETTINGS, 'ssh.helperPolicy', 'never')
    expect(changed.ssh.helperPolicy).toBe('never')
    expect(changed.terminal).toBe(DEFAULT_SETTINGS.terminal)
    expect(DEFAULT_SETTINGS.ssh.helperPolicy).toBe('ask')
  })
})
