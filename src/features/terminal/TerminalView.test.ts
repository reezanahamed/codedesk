import { fireEvent, render, screen } from '@testing-library/svelte'
import { tick } from 'svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { agentContinueCommand } from '../../lib/ipc/agents'
import { copyText, pasteText } from '../../lib/ipc/clipboard'
import { openExternalUrl } from '../../lib/ipc/opener'
import { onPtyExit, ptyForeground, ptySpawn, ptyWrite, type PtyExit } from '../../lib/ipc/pty'
import type { ConnectionId, HostId, SessionId } from '../../lib/ipc/types'
import { activeTerminal } from '../../lib/stores/active-terminal.svelte'
import { ssh } from '../../lib/stores/ssh.svelte'
import { tabs, type Tab } from '../../lib/stores/tabs.svelte'
import { FakeRenderer } from './renderer/fake-renderer'
import TerminalView from './TerminalView.svelte'
import source from './TerminalView.svelte?raw'

const ID = 'aaaaaaaa-0000-4000-8000-000000000001' as SessionId
const ID2 = 'aaaaaaaa-0000-4000-8000-000000000002' as SessionId
let renderer: FakeRenderer
let tab: Tab
let emitExit: (exit: PtyExit) => void = () => {}

vi.mock('./renderer/xterm-renderer', async () => ({
  XtermRenderer: (await import('./renderer/fake-renderer')).FakeRenderer,
}))
vi.mock('../../lib/ipc/pty', () => ({
  ptySpawn: vi.fn(),
  ptyWrite: vi.fn(() => Promise.resolve()),
  ptyResize: vi.fn(() => Promise.resolve()),
  ptyAck: vi.fn(() => Promise.resolve()),
  ptyKill: vi.fn(() => Promise.resolve()),
  ptyForeground: vi.fn(() => Promise.resolve({ pid: 1, name: 'bash', isShell: true })),
  onPtyExit: vi.fn(),
}))
vi.mock('../../lib/ipc/agents', async (original) => ({
  ...(await original<typeof import('../../lib/ipc/agents')>()),
  agentContinueCommand: vi.fn(() => Promise.resolve(null)),
}))
vi.mock('../../lib/ipc/clipboard', () => ({ copyText: vi.fn(), pasteText: vi.fn() }))
vi.mock('../../lib/ipc/opener', () => ({ openExternalUrl: vi.fn(() => Promise.resolve()) }))

async function mount(active = true) {
  tab = tabs.add('/home/me/shop')
  const result = render(TerminalView, { props: { tab, active } })
  await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalled())
  await Promise.resolve()
  if (!FakeRenderer.last) throw new Error('TerminalView created no renderer')
  renderer = FakeRenderer.last
  if (active) await vi.waitFor(() => expect(activeTerminal.current).not.toBeNull())
  return result
}

describe('TerminalView', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    for (const old of [...tabs.tabs]) tabs.close(old.id)
    vi.mocked(ptySpawn).mockResolvedValue(ID)
    vi.mocked(onPtyExit).mockImplementation(async (handler) => {
      emitExit = handler
      return () => {}
    })
    vi.mocked(copyText).mockResolvedValue()
  })

  it('opens the renderer, starts a shell in the tab folder and becomes the active terminal', async () => {
    await mount()
    expect(renderer.opened).toBe(true)
    expect(ptySpawn).toHaveBeenCalledWith(
      expect.objectContaining({ cwd: '/home/me/shop', location: { kind: 'local' } }),
    )
    await vi.waitFor(() => expect(activeTerminal.current).not.toBeNull())
    await vi.waitFor(() => expect(renderer.focused).toBeGreaterThan(0))
  })

  it('tells the tab its session and first program (label)', async () => {
    await mount()
    await vi.waitFor(() => expect(tabs.get(tab.id)?.program).toBe('bash'))
    expect(tabs.get(tab.id)?.sessionId).toBe(ID)
    expect(ptyForeground).toHaveBeenCalledWith(ID)
  })

  it('an inactive tab stays mounted but hidden and takes no shortcuts', async () => {
    const { container, rerender } = await mount(false)
    const box = container.querySelector('.terminal') as HTMLElement
    expect(box.hidden).toBe(true)
    expect(activeTerminal.current).toBeNull()
    await rerender({ tab, active: true })
    expect(box.hidden).toBe(false)
    await vi.waitFor(() => expect(activeTerminal.current).not.toBeNull())
    await rerender({ tab, active: false })
    expect(activeTerminal.current).toBeNull()
    expect(renderer.disposed).toBe(false) // scrollback kept
  })

  it('program titles (OSC 0/2) go to the tab', async () => {
    await mount()
    renderer.callbacks.onTitleChange?.('me@laptop: ~/shop')
    expect(tabs.get(tab.id)?.title).toBe('me@laptop: ~/shop')
  })

  it('typed input goes to the shell', async () => {
    await mount()
    renderer.callbacks.onData('ls\r')
    expect(ptyWrite).toHaveBeenCalledWith(ID, 'ls\r', false)
  })

  it('multi-line paste at a plain prompt asks first; Paste sends it', async () => {
    await mount()
    vi.mocked(pasteText).mockResolvedValue('echo a\necho b')
    activeTerminal.current?.paste()
    expect(await screen.findByRole('alertdialog', { name: 'Paste 2 lines?' })).toBeInTheDocument()
    expect(renderer.pasted).toEqual([])
    await fireEvent.click(screen.getByRole('button', { name: 'Paste' }))
    expect(renderer.pasted).toEqual(['echo a\necho b'])
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })

  it('Cancel drops the paste', async () => {
    await mount()
    vi.mocked(pasteText).mockResolvedValue('a\nb')
    activeTerminal.current?.paste()
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }))
    expect(renderer.pasted).toEqual([])
  })

  it('pastes instantly when the program uses bracketed paste (claude, codex)', async () => {
    await mount()
    renderer.bracketedPaste = true
    vi.mocked(pasteText).mockResolvedValue('long\nprompt\n')
    activeTerminal.current?.paste()
    await vi.waitFor(() => expect(renderer.pasted).toEqual(['long\nprompt\n']))
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })

  it('copy puts the selection on the clipboard (nothing without a selection)', async () => {
    await mount()
    activeTerminal.current?.copy()
    expect(copyText).not.toHaveBeenCalled()
    renderer.selection = 'hello'
    activeTerminal.current?.copy()
    expect(copyText).toHaveBeenCalledWith('hello')
  })

  it('find opens the find bar; typing searches; Escape closes it', async () => {
    await mount()
    activeTerminal.current?.find()
    const input = await screen.findByRole('textbox', { name: 'Find in terminal' })
    await fireEvent.input(input, { target: { value: 'err' } })
    expect(renderer.finds.at(-1)).toEqual({ term: 'err', direction: 'next', incremental: true })
    await fireEvent.keyDown(input, { key: 'Enter', shiftKey: true })
    expect(renderer.finds.at(-1)).toEqual({
      term: 'err',
      direction: 'previous',
      incremental: false,
    })
    await fireEvent.keyDown(input, { key: 'Escape' })
    expect(screen.queryByRole('search')).toBeNull()
  })

  it('links open in the system browser', async () => {
    await mount()
    renderer.callbacks.onLink('https://example.com')
    expect(openExternalUrl).toHaveBeenCalledWith('https://example.com')
  })

  it('`exit` (code 0) closes the tab', async () => {
    await mount()
    emitExit({ sessionId: ID, code: 0, signal: null, lost: false, moved: false })
    expect(tabs.get(tab.id)).toBeUndefined()
  })

  it('after the shell fails, Enter starts a new one in the same tab', async () => {
    await mount()
    emitExit({ sessionId: ID, code: 1, signal: null, lost: false, moved: false })
    expect(String(renderer.written.at(-1))).toContain('exited with code 1')
    expect(tabs.get(tab.id)).toBeDefined()
    renderer.callbacks.onData('x')
    expect(ptyWrite).not.toHaveBeenCalled()
    vi.mocked(ptySpawn).mockResolvedValue(ID2)
    renderer.callbacks.onData('\r')
    await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalledTimes(2))
    await vi.waitFor(() => expect(tabs.get(tab.id)?.sessionId).toBe(ID2))
  })

  it('a local shell that fails to start says so; Enter tries again', async () => {
    vi.mocked(ptySpawn).mockRejectedValueOnce({ code: 'pty_spawn_failed', message: 'no shell' })
    await mount()
    await vi.waitFor(() => expect(renderer.written.join('')).toContain('No terminal'))
    vi.mocked(ptySpawn).mockResolvedValue(ID2)
    renderer.callbacks.onData('\r')
    await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalledTimes(2))
  })

  it('unmount kills the shell and disposes the renderer', async () => {
    const { unmount } = await mount()
    const { ptyKill } = await import('../../lib/ipc/pty')
    unmount()
    expect(ptyKill).toHaveBeenCalledWith(ID)
    expect(renderer.disposed).toBe(true)
    expect(activeTerminal.current).toBeNull()
  })

  it('a server terminal that was lost gets a new shell after reconnecting', async () => {
    const connectionId = 'c1' as ConnectionId
    const state = (kind: 'connected' | 'lost') =>
      ssh.applyState({
        connectionId,
        hostId: 'h1' as HostId,
        name: 'prod',
        helper: { kind: 'unavailable', message: 'no helper for FreeBSD' },
        state:
          kind === 'connected'
            ? { kind }
            : { kind: 'reconnecting', attempt: 1, attempts: 5, waitMs: 1000 },
      })
    state('connected')
    tab = tabs.add(null, { kind: 'remote', connectionId }, 'prod')
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    expect(FakeRenderer.last?.written.join('')).toContain(
      'stop if the connection drops (no helper for FreeBSD)',
    )
    expect(tab.keepRunning).toBe(false)
    // The terminal ends before the app hears that the connection broke.
    emitExit({ sessionId: ID, code: 1, signal: null, lost: true, moved: false })
    await tick()
    expect(ptySpawn).toHaveBeenCalledTimes(1)
    state('lost')
    await tick()
    expect(ptySpawn).toHaveBeenCalledTimes(1)
    vi.mocked(ptySpawn).mockResolvedValue(ID2)
    state('connected')
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID2))
    expect(ptySpawn).toHaveBeenCalledTimes(2)
    expect(tabs.tabs).toHaveLength(1)
  })

  it('an install tab whose server terminal failed to start installs again on Enter', async () => {
    const connectionId = 'c1' as ConnectionId
    ssh.applyState({
      connectionId,
      hostId: 'h1' as HostId,
      name: 'prod',
      helper: { kind: 'unavailable', message: 'no helper' },
      state: { kind: 'connected' },
    })
    tab = tabs.add(null, { kind: 'remote', connectionId }, 'prod')
    tab.setup = { agent: 'claude', action: 'install' }
    vi.mocked(ptySpawn).mockRejectedValueOnce({ code: 'pty_spawn_failed', message: 'refused' })
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(FakeRenderer.last?.written.join('')).toContain('No terminal'))
    FakeRenderer.last?.callbacks.onData('\r')
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    expect(vi.mocked(ptySpawn).mock.calls.map(([options]) => options.setup)).toEqual([
      tab.setup,
      tab.setup,
    ])
  })

  it('restored: the bar continues the conversation; a kept server terminal says so instead', async () => {
    vi.mocked(agentContinueCommand).mockResolvedValue('claude --continue')
    tab = tabs.add('/home/me/shop')
    tab.restored = { agent: 'claude', attached: false }
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    expect(screen.getByText(/was running here before you closed the app/)).toBeInTheDocument()
    expect(await screen.findByText('claude --continue')).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Continue conversation' }))
    expect(ptyWrite).toHaveBeenCalledWith(ID, 'claude --continue\r')
    await vi.waitFor(() => expect(screen.queryByText(/before you closed the app/)).toBeNull())
    expect(tab.restored).toBeNull()
  })

  it('restored: Dismiss closes the bar; it hides while an agent runs', async () => {
    tab = tabs.add('/home/me/shop')
    tab.restored = { agent: 'codex', attached: false }
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    tab.state = 'working'
    await tick()
    expect(screen.queryByText(/before you closed the app/)).toBeNull()
    tab.state = 'shell'
    // Not into vim either (review v0.6.0 #9).
    tab.busy = true
    await tick()
    expect(screen.queryByText(/before you closed the app/)).toBeNull()
    tab.busy = false
    await tick()
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(screen.queryByText(/before you closed the app/)).toBeNull()
  })

  it('restored on a server with the helper: a green line, no bar', async () => {
    const connectionId = 'c3' as ConnectionId
    ssh.applyState({
      connectionId,
      hostId: 'h3' as HostId,
      name: 'prod',
      helper: { kind: 'active' },
      state: { kind: 'connected' },
    })
    tab = tabs.add(null, { kind: 'remote', connectionId }, 'prod')
    tab.attach = ID
    tab.restored = { agent: 'claude', attached: true }
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    expect(FakeRenderer.last?.written.join('')).toContain(
      'Reconnected to prod — the helper kept this session running.',
    )
    expect(screen.queryByText(/before you closed the app/)).toBeNull()
  })

  it('with the helper: opens a running terminal, and again after another app took it', async () => {
    const connectionId = 'c2' as ConnectionId
    ssh.applyState({
      connectionId,
      hostId: 'h2' as HostId,
      name: 'prod',
      helper: { kind: 'active' },
      state: { kind: 'connected' },
    })
    tab = tabs.add(null, { kind: 'remote', connectionId }, 'prod')
    tab.attach = ID
    render(TerminalView, { props: { tab, active: true } })
    await vi.waitFor(() => expect(tab.sessionId).toBe(ID))
    const wanted = expect.objectContaining({ keepRunning: true, attach: ID })
    expect(ptySpawn).toHaveBeenLastCalledWith(wanted)
    expect(tab.keepRunning).toBe(true)
    emitExit({ sessionId: ID, code: 1, signal: null, lost: false, moved: true })
    expect(tabs.tabs).toHaveLength(1)
    FakeRenderer.last?.callbacks.onData('\r')
    await vi.waitFor(() => expect(ptySpawn).toHaveBeenCalledTimes(2))
    expect(ptySpawn).toHaveBeenLastCalledWith(wanted)
  })
})

it('the fit addon must not count the padding as free space (terminal over the status bar)', () => {
  // jsdom has no layout, so this only guards the rule; measured in a real browser.
  expect(source).toMatch(/\.host \{[^}]*box-sizing: content-box;/)
})
