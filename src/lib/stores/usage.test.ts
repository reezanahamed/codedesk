import { beforeEach, describe, expect, it, vi } from 'vitest'
import { configGet, configSet } from '../ipc/config'
import type { SessionId } from '../ipc/types'
import { usageConnectClaude, usageDisconnectClaude, usageGet, type AgentUsage } from '../ipc/usage'
import { TabsStore } from './tabs.svelte'
import { UsageStore } from './usage.svelte'

vi.mock('../ipc/config', () => ({ configGet: vi.fn(), configSet: vi.fn() }))
vi.mock('../ipc/usage', () => ({
  usageGet: vi.fn(),
  usageConnectClaude: vi.fn(),
  usageDisconnectClaude: vi.fn(),
}))

const sessionId = 's' as SessionId
const claude = (connected: boolean, sessionInfo = connected): AgentUsage => ({
  agent: 'claude',
  connected,
  sessionInfo,
  windows: [],
  updatedAtMs: null,
})
const running = { sessionId, agent: 'claude', state: 'idle', kind: null, message: null } as const

async function setup() {
  const tabs = new TabsStore()
  const tab = tabs.add(null)
  tab.sessionId = sessionId
  const usage = new UsageStore(tabs)
  const onError = vi.fn()
  usage.onError = onError
  await usage.load()
  return { tab, usage, onError }
}

describe('UsageStore', () => {
  beforeEach(() => {
    vi.resetAllMocks()
    vi.mocked(configGet).mockResolvedValue(null)
    vi.mocked(configSet).mockResolvedValue()
    vi.mocked(usageGet).mockResolvedValue([claude(false)])
  })

  it('asks by itself only once', async () => {
    const { usage } = await setup()
    usage.applyAgentState(running)
    expect(usage.asking).toBe(true)
    expect(configSet).toHaveBeenCalledWith('claude-usage-asked', true)
    usage.cancel()
    usage.applyAgentState(running)
    expect(usage.asking).toBe(false)
    usage.ask()
    expect(usage.asking).toBe(true)
  })

  it('does not ask when asked before, connected, on a server or in an install tab', async () => {
    vi.mocked(configGet).mockResolvedValue(true)
    const before = await setup()
    before.usage.applyAgentState(running)
    expect(before.usage.asking).toBe(false)

    vi.mocked(configGet).mockResolvedValue(null)
    vi.mocked(usageGet).mockResolvedValue([claude(true)])
    const connected = await setup()
    connected.usage.applyAgentState(running)
    expect(connected.usage.asking).toBe(false)

    vi.mocked(usageGet).mockResolvedValue([claude(false)])
    const install = await setup()
    install.tab.setup = { agent: 'claude', action: 'install' }
    install.usage.applyAgentState(running)
    expect(install.usage.asking).toBe(false)
    install.usage.applyAgentState({ ...running, sessionId: 'other' as SessionId })
    expect(install.usage.asking).toBe(false)
  })

  it('asks users who connected before v0.4.1 once more', async () => {
    vi.mocked(configGet).mockImplementation((key) => Promise.resolve(key === 'claude-usage-asked'))
    vi.mocked(usageGet).mockResolvedValue([claude(true, false)])
    const { usage } = await setup()
    usage.applyAgentState(running)
    expect(usage.asking).toBe(true)
    expect(configSet).toHaveBeenCalledWith('claude-session-info-asked', true)
    usage.cancel()
    usage.applyAgentState(running)
    expect(usage.asking).toBe(false)
  })

  it('connects, disconnects and reports errors', async () => {
    const { usage, onError } = await setup()
    vi.mocked(usageConnectClaude).mockResolvedValue([claude(true)])
    usage.ask()
    await usage.connect()
    expect(usage.asking).toBe(false)
    expect(usage.agents[0]?.connected).toBe(true)

    const error = { code: 'usage_broken_settings', message: 'no' }
    vi.mocked(usageDisconnectClaude).mockRejectedValue(error)
    expect(await usage.disconnect()).toBe(false)
    expect(onError).toHaveBeenCalledWith("Couldn't disconnect Claude usage", error)
    expect(usage.busy).toBe(false)
    expect(usage.agents[0]?.connected).toBe(true)
  })
})
