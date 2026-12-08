import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { SessionId } from '../../lib/ipc/types'
import {
  usageContext,
  type AgentUsage,
  type ContextList,
  type SessionInfo,
} from '../../lib/ipc/usage'
import { sessionInfo } from '../../lib/stores/session-info.svelte'
import { tabs } from '../../lib/stores/tabs.svelte'
import { usage } from '../../lib/stores/usage.svelte'
import SessionStatus from './SessionStatus.svelte'
import { contextRows } from './session-text'

vi.mock('../../lib/ipc/usage', () => ({ usageContext: vi.fn(), usageSessions: vi.fn() }))

const A = 'a' as SessionId
const B = 'b' as SessionId
const claudeUsage = (sessionInfo: boolean): AgentUsage => ({
  agent: 'claude',
  connected: true,
  sessionInfo,
  windows: [],
  updatedAtMs: null,
})
const info = (changes: Partial<SessionInfo> = {}): SessionInfo => ({
  sessionId: A,
  agent: 'claude',
  found: true,
  model: 'Opus 5.5',
  effort: 'high',
  usedPercent: 10,
  usedTokens: 98_900,
  windowTokens: 1_000_000,
  ...changes,
})
const EMPTY = { model: null, effort: null, usedPercent: null, usedTokens: null, windowTokens: null }
const LIST: ContextList = {
  usedTokens: 320_000,
  windowTokens: 1_000_000,
  rows: [
    { name: 'Skills', tokens: 20_000, kind: 'used' },
    { name: 'Free space', tokens: 647_000, kind: 'free' },
    { name: 'Messages', tokens: 300_000, kind: 'used' },
    { name: 'Something new', tokens: 500, kind: 'used' },
    { name: 'Autocompact buffer', tokens: 33_000, kind: 'buffer' },
  ],
}

const item = () => screen.getByRole('button', { expanded: false })
const popup = () => screen.queryByRole('dialog', { name: 'Session details' })

describe('SessionStatus', () => {
  beforeEach(() => {
    vi.resetAllMocks()
    sessionInfo.close()
    sessionInfo.infos = []
    tabs.tabs = []
    for (const sessionId of [B, A]) tabs.add(null).sessionId = sessionId
    usage.agents = [claudeUsage(true)]
    usage.asking = false
  })

  it.each([
    ['normal', info(), 'Opus 5.5 · high · context 10%', '--accent'],
    ['from 70%', info({ usedPercent: 78 }), 'Opus 5.5 · high · context 78%', '--warning'],
    ['from 90%', info({ usedPercent: 93 }), 'Opus 5.5 · high · context 93%', '--danger'],
    [
      'no reply yet',
      info({ usedPercent: null, usedTokens: null }),
      'Opus 5.5 · high · context –',
      null,
    ],
    ['no effort', info({ effort: null }), 'Opus 5.5 · context 10%', '--accent'],
    [
      'codex, effort not chosen',
      info({ agent: 'codex', model: 'gpt-6.2-sol', effort: null, usedPercent: 8.4 }),
      'gpt-6.2-sol · default · context 8%',
      '--accent',
    ],
    [
      'codex not found',
      info({ agent: 'codex', found: false, ...EMPTY }),
      'codex · context –',
      null,
    ],
  ])('shows: %s', (_name, shown, text, color) => {
    sessionInfo.infos = [shown]
    render(SessionStatus)
    expect(item().textContent?.replace(/\s+/g, ' ').trim()).toBe(text)
    if (color) expect(screen.getByText(/%$/).getAttribute('style')).toContain(color)
  })

  it('shows nothing for a shell, and only the selected tab', async () => {
    sessionInfo.infos = [info({ sessionId: B, model: 'Sonnet 5.5' })]
    render(SessionStatus)
    expect(screen.queryByRole('button')).toBeNull()
    tabs.select(tabs.bySession(B)!.id)
    expect(await screen.findByText('Sonnet 5.5 · high')).toBeInTheDocument()
  })

  it('claude without permission: a click opens the Connect window', async () => {
    usage.agents = [claudeUsage(false)]
    sessionInfo.infos = [info({ found: false, ...EMPTY })]
    render(SessionStatus)
    await fireEvent.click(screen.getByRole('button', { name: 'claude · Connect…' }))
    expect(usage.asking).toBe(true)
    expect(usageContext).not.toHaveBeenCalled()
  })

  it('a click reads the full list; Refresh reads it again; Escape closes', async () => {
    let answer: (list: ContextList) => void = () => {}
    vi.mocked(usageContext).mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    sessionInfo.infos = [info()]
    render(SessionStatus)
    expect(usageContext).not.toHaveBeenCalled()
    const button = item()
    await fireEvent.click(button)
    expect(popup()).toHaveTextContent('Context 10% used')
    expect(popup()).toHaveTextContent('Asking claude for the list')
    expect(screen.getByRole('button', { name: 'Refresh' })).toBeDisabled()

    answer(LIST)
    expect(await screen.findByText('Messages')).toBeInTheDocument()
    expect(popup()).toHaveTextContent('Context 32% used')
    expect(popup()).toHaveTextContent('320K / 1M')
    const names = screen.getAllByRole('listitem').map((row) => row.textContent?.trim())
    expect(names[0]).toMatch(/Messages\s*300K\s*30.0%/)

    await fireEvent.click(screen.getByRole('button', { name: 'Refresh' }))
    expect(usageContext).toHaveBeenCalledTimes(2)

    await fireEvent.keyDown(popup()!, { key: 'Escape' })
    expect(popup()).toBeNull()
    expect(button).toHaveFocus()
    answer(LIST) // After closing: ignored.
    await vi.waitFor(() => expect(sessionInfo.contextState).toBe('none'))
    expect(sessionInfo.context).toBeNull()
  })

  it('shows the totals when the list cannot be read', async () => {
    vi.mocked(usageContext).mockRejectedValue({ code: 'usage_context', message: 'no' })
    sessionInfo.infos = [info()]
    render(SessionStatus)
    await fireEvent.click(item())
    expect(await screen.findByText(/full list couldn't be read/)).toBeInTheDocument()
    expect(popup()).toHaveTextContent('98.9K / 1M')
    await fireEvent.pointerDown(document.body)
    expect(popup()).toBeNull()
  })

  it('codex: totals only, or what to do', async () => {
    sessionInfo.infos = [info({ agent: 'codex' })]
    render(SessionStatus)
    await fireEvent.click(item())
    expect(popup()).toHaveTextContent('Codex gives only the totals')
    expect(screen.queryByRole('button', { name: 'Refresh' })).toBeNull()
    expect(usageContext).not.toHaveBeenCalled()
    sessionInfo.apply([info({ agent: 'codex', found: false, ...EMPTY })])
    expect(await screen.findByText(/Send codex a message/)).toBeInTheDocument()
    sessionInfo.apply([])
    await vi.waitFor(() => expect(popup()).toBeNull())
  })

  it('a list that comes late does not land in another tab', async () => {
    const answers: ((list: ContextList) => void)[] = []
    vi.mocked(usageContext).mockImplementation(
      () => new Promise((resolve) => void answers.push(resolve)),
    )
    sessionInfo.infos = [info(), info({ sessionId: B })]
    sessionInfo.open()
    tabs.select(tabs.bySession(B)!.id)
    expect(sessionInfo.popupOpen).toBe(false)
    sessionInfo.open()
    // One hidden claude at a time.
    expect(answers).toHaveLength(1)
    answers[0]!(LIST)
    await vi.waitFor(() => expect(usageContext).toHaveBeenLastCalledWith(B))
    expect(sessionInfo.contextState).toBe('loading')
    answers[1]!({ ...LIST, usedTokens: 5 })
    await vi.waitFor(() => expect(sessionInfo.context?.usedTokens).toBe(5))
  })
})

it('contextRows: biggest first, then buffer and free space; unknown names have a color', () => {
  const rows = contextRows(LIST)
  expect(rows.map((row) => row.name)).toEqual([
    'Messages',
    'Skills',
    'Something new',
    'Autocompact buffer',
    'Free space',
  ])
  expect(rows[2]!.color).toBe('var(--context-other)')
  expect(rows.map((row) => row.inBar)).toEqual([true, true, true, true, false])
})
