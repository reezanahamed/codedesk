import { beforeEach, describe, expect, it, vi } from 'vitest'
import { agentNotify, agentsInstalled } from '../ipc/agents'
import { DEFAULT_SETTINGS, type Settings } from '../ipc/settings'
import type { SessionId } from '../ipc/types'
import { AgentsStore } from './agents.svelte'
import { TabsStore } from './tabs.svelte'

vi.mock('../ipc/agents', async (original) => ({
  ...(await original<typeof import('../ipc/agents')>()),
  agentNotify: vi.fn(() => Promise.resolve()),
  agentsInstalled: vi.fn(),
}))

type Prefs = Settings['notifications']

function setup(prefs: Partial<Prefs> = {}) {
  const tabs = new TabsStore()
  const sound = vi.fn()
  let current: Prefs = { ...DEFAULT_SETTINGS.notifications, ...prefs }
  const agents = new AgentsStore(tabs, { homeAt: () => null }, () => current, sound)
  const watched = tabs.add('/p/shop')
  tabs.setSession(watched.id, 's1' as SessionId)
  const other = tabs.add('/p/api')
  tabs.setSession(other.id, 's2' as SessionId)
  const needs = (sessionId: string) =>
    agents.applyState({
      sessionId: sessionId as SessionId,
      agent: 'claude',
      state: 'needs',
      kind: 'permission',
      message: null,
    })
  const setPrefs = (next: Partial<Prefs>) => (current = { ...current, ...next })
  return { tabs, agents, sound, needs, setPrefs, watched, other }
}

describe('AgentsStore check', () => {
  it('a check asked for during a failing one still runs', async () => {
    const { agents } = setup()
    let fail: (error: unknown) => void = () => {}
    vi.mocked(agentsInstalled)
      .mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)))
      .mockResolvedValueOnce([{ id: 'codex', installed: true, version: '0.173.0', missing: null }])
    const first = agents.check()
    void agents.check() // An install tab finished.
    fail({ code: 'agent_check_failed', message: 'busy' })
    await first
    expect(agents.installed?.map((agent) => agent.id)).toEqual(['codex'])
    expect(agents.checkError).toBeNull()
    expect(agents.checking).toBe(false)
  })
})

describe('AgentsStore notifications', () => {
  beforeEach(() => vi.mocked(agentNotify).mockClear())

  it('popup for a tab you are not looking at, none when the setting is off', () => {
    const { agents, needs, setPrefs, watched } = setup()
    needs('s1')
    expect(agents.popups.map((tab) => tab.id)).toEqual([watched.id])
    setPrefs({ popup: false })
    expect(agents.popups).toEqual([])
  })

  it('the settings page covers the terminal: its tab gets a popup too', () => {
    const { tabs, agents, needs, other } = setup()
    tabs.openSettings()
    needs('s2')
    expect(agents.popups.map((tab) => tab.id)).toEqual([other.id])
  })

  it('system notification only in the background and only if on', () => {
    const { agents, needs, setPrefs } = setup()
    needs('s1')
    expect(agentNotify).not.toHaveBeenCalled()
    agents.windowFocused = false
    setPrefs({ system: false })
    needs('s2')
    expect(agentNotify).not.toHaveBeenCalled()
  })

  it('in the background with the setting on, a notification is sent', () => {
    const { agents, needs } = setup()
    agents.windowFocused = false
    needs('s2')
    expect(agentNotify).toHaveBeenCalledOnce()
  })

  it('sound only when on, and not for the tab you look at', () => {
    const quiet = setup()
    quiet.needs('s1')
    expect(quiet.sound).not.toHaveBeenCalled()

    const loud = setup({ sound: true })
    loud.needs('s2')
    expect(loud.sound).not.toHaveBeenCalled()
    loud.needs('s1')
    expect(loud.sound).toHaveBeenCalledOnce()
  })
})
