import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import CloseAppDialog from '../../features/app-close/CloseAppDialog.svelte'
import type { AppError, ConnectionId, SessionId } from '../ipc/types'
import { CloseAppStore } from './close-app.svelte'
import { tabLabel, TabsStore } from './tabs.svelte'

const REMOTE = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const

function setup() {
  const tabs = new TabsStore()
  const destroy = vi.fn(() => Promise.resolve())
  const store = new CloseAppStore(tabs, (tab) => tabLabel(tab, null), destroy)
  let next = 0
  /** A tab with a started session; returns its session id. */
  const open = (folder: string | null, remote = false, keepRunning = false) => {
    const tab = remote ? tabs.add(folder, REMOTE, 'prod') : tabs.add(folder)
    const sessionId = `s${++next}` as SessionId
    tabs.setSession(tab.id, sessionId, keepRunning)
    return sessionId
  }
  const program = (sessionId: SessionId, name: string) =>
    tabs.applyForeground({ sessionId, process: { pid: 1, name, isShell: false } })
  /** `claude` runs in front and reports its state. */
  const agent = (sessionId: SessionId, state: 'working' | 'needs' | 'shell') => {
    program(sessionId, 'claude')
    tabs.applyAgentState({ sessionId, agent: 'claude', state, kind: null, message: null })
  }
  return { tabs, store, destroy, open, agent, program }
}

describe('CloseAppStore', () => {
  it('closes at once when nothing would stop (shells, kept server tabs)', () => {
    const { store, open, agent } = setup()
    open('/p/shop')
    agent(open(null, true, true), 'working')
    expect(store.request()).toBe(false)
    expect(store.asking).toBe(false)
    expect(store.keptServers).toEqual(['prod'])
  })

  it('asks while local agents run; lists them in tab order', () => {
    const { store, open, agent, program } = setup()
    agent(open('/p/shop'), 'working')
    open('/p/api')
    agent(open('/p/web'), 'needs')
    program(open('/p/dev'), 'vim')
    expect(store.request()).toBe(true)
    expect(store.asking).toBe(true)
    expect(store.stopped.map((p) => [p.label, p.state, p.isAgent])).toEqual([
      ['claude · shop', 'working', true],
      ['claude · web', 'needs you', true],
      ['vim · dev', 'running', false],
    ])
    // A second close while the dialog shows keeps it open.
    expect(store.request()).toBe(true)
  })

  it('an agent on a server without the helper stops too', () => {
    const { store, open, agent } = setup()
    agent(open(null, true), 'working')
    expect(store.request()).toBe(true)
    expect(store.stopped[0]?.remote).toBe(true)
  })

  it('Close anyway destroys the window; a failure is shown and the dialog closes', async () => {
    const { store, destroy, open, agent } = setup()
    agent(open('/p/shop'), 'working')
    store.request()
    await store.confirm()
    expect(destroy).toHaveBeenCalledOnce()
    const onError = vi.fn()
    store.onError = onError
    destroy.mockRejectedValueOnce({ code: 'x', message: 'no' } satisfies AppError)
    await store.confirm()
    expect(store.asking).toBe(false)
    expect(onError).toHaveBeenCalledWith("Couldn't close the app", { code: 'x', message: 'no' })
  })

  it('a restart for an update installs at once when nothing would stop', async () => {
    const { store, destroy, open } = setup()
    open('/p/shop')
    const install = vi.fn(() => Promise.resolve())
    const beforeClose = vi.fn()
    store.beforeClose = beforeClose
    await store.restart(install)
    expect(beforeClose).toHaveBeenCalledOnce()
    expect(install).toHaveBeenCalledOnce()
    expect(destroy).not.toHaveBeenCalled()
  })

  it('a restart asks while agents run; a failed install is shown', async () => {
    const { store, open, agent } = setup()
    agent(open('/p/shop'), 'working')
    const install = vi.fn(() => Promise.reject({ code: 'update', message: 'refused' }))
    const onError = vi.fn()
    store.onError = onError
    await store.restart(install)
    expect(store.asking).toBe(true)
    expect(store.reason).toBe('restart')
    expect(install).not.toHaveBeenCalled()
    await store.confirm()
    expect(store.asking).toBe(false)
    expect(onError).toHaveBeenCalledWith("Couldn't install the update", {
      code: 'update',
      message: 'refused',
    })
    // The close button afterwards closes again, without installing.
    store.request()
    expect(store.reason).toBe('close')
  })
})

describe('CloseAppDialog (screen 6)', () => {
  const claude = (label: string, remote = false) => ({
    label,
    state: 'working',
    tone: 'accent' as const,
    remote,
    isAgent: true,
  })

  it('lists the agents, the kept servers, and asks', async () => {
    const onconfirm = vi.fn()
    const oncancel = vi.fn()
    render(CloseAppDialog, {
      stopped: [claude('claude · shop'), claude('codex · shop')],
      keptServers: ['prod'],
      onconfirm,
      oncancel,
    })
    expect(screen.getByRole('alertdialog', { name: 'Close CodeDesk?' })).toBeInTheDocument()
    expect(screen.getByText('2 agents are still running on this computer:')).toBeInTheDocument()
    expect(screen.getByText('claude · shop')).toBeInTheDocument()
    expect(screen.getByText('Closing the app stops them.')).toBeInTheDocument()
    expect(screen.getByText('prod tabs keep running on the server.')).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(oncancel).toHaveBeenCalledOnce()
    await fireEvent.click(screen.getByRole('button', { name: 'Close anyway' }))
    expect(onconfirm).toHaveBeenCalledOnce()
  })

  it('one program, or one on a server: other words', () => {
    render(CloseAppDialog, {
      stopped: [{ ...claude('vim · dev', true), isAgent: false }],
      keptServers: [],
      onconfirm: () => {},
      oncancel: () => {},
    })
    expect(screen.getByText('1 program is still running:')).toBeInTheDocument()
    expect(screen.getByText('Closing the app stops it.')).toBeInTheDocument()
  })

  it('asked by an update: restart words', () => {
    render(CloseAppDialog, {
      stopped: [claude('claude · shop')],
      keptServers: [],
      restart: true,
      onconfirm: () => {},
      oncancel: () => {},
    })
    expect(screen.getByRole('alertdialog', { name: 'Restart CodeDesk?' })).toBeInTheDocument()
    expect(screen.getByText('Restarting the app stops it.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Restart anyway' })).toBeInTheDocument()
  })

  it('the last agent finished while it asks: no "0 agents"', () => {
    render(CloseAppDialog, {
      stopped: [],
      keptServers: [],
      onconfirm: () => {},
      oncancel: () => {},
    })
    expect(screen.getByText('Nothing runs any more: nothing will stop.')).toBeInTheDocument()
    expect(screen.queryByText(/0 agents|stops them/)).toBeNull()
  })
})
