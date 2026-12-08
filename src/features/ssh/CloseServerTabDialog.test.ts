import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import { ptyDetach } from '../../lib/ipc/pty'
import type { ConnectionInfo } from '../../lib/ipc/ssh'
import type { ConnectionId, HostId, SessionId } from '../../lib/ipc/types'
import { ssh } from '../../lib/stores/ssh.svelte'
import { tabActions } from '../../lib/stores/tab-actions.svelte'
import { tabs } from '../../lib/stores/tabs.svelte'
import CloseServerTabDialog from './CloseServerTabDialog.svelte'

vi.mock('../../lib/ipc/pty', () => ({
  ptyDetach: vi.fn(() => Promise.resolve()),
  ptyForeground: vi.fn(),
}))

const ID = 'c' as ConnectionId
const button = (name: RegExp) => screen.getByRole<HTMLButtonElement>('button', { name })

function open(kind: 'connected' | 'connecting') {
  const info: ConnectionInfo = {
    connectionId: ID,
    hostId: 'h' as HostId,
    name: 'prod',
    state: { kind },
    helper: { kind: 'active' },
  }
  ssh.applyState(info)
  const tab = tabs.add(null, { kind: 'remote', connectionId: ID }, 'prod')
  tabs.setSession(tab.id, 's' as SessionId, true)
  tabActions.pendingClose = { tabId: tab.id, program: 'claude', canKeep: true }
  render(CloseServerTabDialog, { props: { pending: tabActions.pendingClose } })
}

beforeEach(() => {
  vi.clearAllMocks()
  for (const tab of [...tabs.tabs]) tabs.close(tab.id)
})

it('keeps the program running: the first choice', async () => {
  open('connected')
  expect(screen.getByText('claude is still running on prod')).toBeTruthy()
  expect(document.activeElement).toBe(button(/^Keep it running/))
  await fireEvent.click(button(/^Keep it running/))
  await vi.waitFor(() => expect(tabs.tabs).toHaveLength(0))
  expect(ptyDetach).toHaveBeenCalledWith('s')
})

it('stops it by closing the tab, only with a connection', async () => {
  open('connecting')
  expect(button(/^Stop claude/).disabled).toBe(true)
  ssh.applyState({ ...ssh.connectionsOfHost('h' as HostId)[0]!, state: { kind: 'connected' } })
  await vi.waitFor(() => expect(button(/^Stop claude/).disabled).toBe(false))
  await fireEvent.click(button(/^Stop claude/))
  expect(tabs.tabs).toHaveLength(0)
  expect(ptyDetach).not.toHaveBeenCalled()
})
