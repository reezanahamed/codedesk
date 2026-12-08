import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { usageDisconnectClaude, type AgentUsage } from '../../lib/ipc/usage'
import { usage } from '../../lib/stores/usage.svelte'
import { shownWindow, windowLabel } from './usage-text'
import UsagePanel from './UsagePanel.svelte'

vi.mock('../../lib/ipc/usage', () => ({
  usageGet: vi.fn(),
  usageConnectClaude: vi.fn(),
  usageDisconnectClaude: vi.fn(),
}))

const HOUR = 3_600_000
const agent = (changes: Partial<AgentUsage>): AgentUsage => ({
  agent: 'codex',
  connected: true,
  sessionInfo: true,
  windows: [],
  updatedAtMs: null,
  ...changes,
})

describe('usage texts', () => {
  it('names windows by their length', () => {
    expect([300, 10080, 1440, 43200].map(windowLabel)).toEqual(['5h', 'week', '24h', '30d'])
  })

  it('a window that has reset since the last report is not known', () => {
    const window = { minutes: 300, usedPercent: 80, resetsAtMs: 1000 }
    expect(shownWindow(window, 999)).toMatchObject({ percent: 80, note: 'resets in 1m' })
    expect(shownWindow(window, 1000)).toMatchObject({ percent: null })
    expect(shownWindow({ ...window, resetsAtMs: null }, 5).note).toBe('')
  })
})

describe('UsagePanel', () => {
  beforeEach(() => void (usage.agents = []))

  it('shows bars, age, and the note when numbers are old', () => {
    const now = Date.now()
    usage.agents = [
      agent({
        agent: 'claude',
        windows: [{ minutes: 300, usedPercent: 72, resetsAtMs: now + HOUR }],
        updatedAtMs: now,
      }),
      agent({
        windows: [{ minutes: 10080, usedPercent: 54, resetsAtMs: now + 48 * HOUR }],
        updatedAtMs: now - 3 * HOUR,
      }),
    ]
    render(UsagePanel)
    expect(screen.getByRole('meter', { name: 'claude 5h usage' })).toBeInTheDocument()
    expect(screen.getByRole('meter', { name: 'codex week usage' })).toBeInTheDocument()
    expect(screen.getByText('updated just now')).toBeInTheDocument()
    expect(screen.getByText('3 hours ago')).toBeInTheDocument()
    expect(screen.getByText(/only from agents on this computer/)).toBeInTheDocument()
  })

  it('offers Connect… and Disconnect for claude only', async () => {
    usage.agents = [agent({ agent: 'claude', connected: false }), agent({})]
    render(UsagePanel)
    expect(screen.getByText(/No numbers yet. They come with codex's next reply/)).toBeVisible()
    expect(screen.queryByText(/on this computer/)).toBeNull()
    await fireEvent.click(screen.getByRole('button', { name: 'Connect…' }))
    expect(usage.asking).toBe(true)
    usage.cancel()

    usage.apply([agent({ agent: 'claude' }), agent({})])
    vi.mocked(usageDisconnectClaude).mockResolvedValue([agent({ connected: false })])
    await fireEvent.click(await screen.findByRole('button', { name: 'Disconnect Claude usage' }))
    expect(usageDisconnectClaude).toHaveBeenCalled()
  })
})
