import { expect, it, vi } from 'vitest'
import type { SessionId } from '../ipc/types'
import { usageContext, type ContextList } from '../ipc/usage'
import { SessionInfoStore } from './session-info.svelte'
import { TabsStore } from './tabs.svelte'

vi.mock('../ipc/usage', () => ({ usageContext: vi.fn(), usageSessions: vi.fn() }))

const A = 'a' as SessionId
const list = (usedTokens: number): ContextList => ({
  usedTokens,
  windowTokens: 1_000_000,
  rows: [],
})

it('refresh during a read reads again: the old numbers are not shown as new', async () => {
  const tabs = new TabsStore()
  tabs.add(null).sessionId = A
  const store = new SessionInfoStore(tabs)
  store.openFor = A
  let finishFirst: (value: ContextList) => void = () => {}
  vi.mocked(usageContext)
    .mockImplementationOnce(() => new Promise((resolve) => (finishFirst = resolve)))
    .mockResolvedValueOnce(list(500_000))
  const first = store.refresh()
  void store.refresh() // Clicked while the first read runs.
  finishFirst(list(100_000))
  await first
  expect(usageContext).toHaveBeenCalledTimes(2)
  expect(store.contextState).toBe('loaded')
  expect(store.context?.usedTokens).toBe(500_000)
})
