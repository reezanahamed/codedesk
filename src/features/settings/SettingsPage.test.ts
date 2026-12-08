import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  DEFAULT_SETTINGS,
  settingsChoices,
  settingsOpenFile,
  settingsSet,
} from '../../lib/ipc/settings'
import { agentsInstalled } from '../../lib/ipc/agents'
import { sshHelperHosts, sshRemoveHelper } from '../../lib/ipc/ssh'
import type { ConnectionId, HostId } from '../../lib/ipc/types'
import { usageDisconnectClaude } from '../../lib/ipc/usage'
import { ssh } from '../../lib/stores/ssh.svelte'
import { settings, withSetting } from '../../lib/stores/settings.svelte'
import { usage } from '../../lib/stores/usage.svelte'
import SettingsPage from './SettingsPage.svelte'

vi.mock('../../lib/ipc/settings', async (original) => ({
  ...(await original<typeof import('../../lib/ipc/settings')>()),
  settingsGet: vi.fn(),
  settingsSet: vi.fn(),
  settingsChoices: vi.fn(),
  settingsOpenFile: vi.fn(),
}))

vi.mock('../../lib/ipc/app', () => ({ appVersion: vi.fn(() => Promise.resolve('1.0.0')) }))
vi.mock('../../lib/ipc/agents', async (original) => ({
  ...(await original<typeof import('../../lib/ipc/agents')>()),
  agentsInstalled: vi.fn(),
}))
vi.mock('../../lib/ipc/usage', async (original) => ({
  ...(await original<typeof import('../../lib/ipc/usage')>()),
  usageDisconnectClaude: vi.fn(),
}))

vi.mock('../../lib/ipc/ssh', async (original) => ({
  ...(await original<typeof import('../../lib/ipc/ssh')>()),
  sshHelperHosts: vi.fn(() => Promise.resolve([])),
  sshRemoveHelper: vi.fn(() => Promise.resolve()),
}))

const claude = (connected: boolean) => ({
  agent: 'claude',
  connected,
  sessionInfo: connected,
  windows: [],
  updatedAtMs: null,
})

describe('SettingsPage', () => {
  beforeEach(() => {
    settings.value = DEFAULT_SETTINGS
    vi.mocked(settingsSet).mockImplementation((key, value) =>
      Promise.resolve({
        settings: withSetting(settings.value, key, value),
        warnings: [],
        path: '/cfg',
      }),
    )
    vi.mocked(settingsChoices).mockResolvedValue({
      fonts: ['JetBrains Mono', 'Ubuntu Mono'],
      shells: [{ name: 'fish', path: '/usr/bin/fish' }],
      loginShell: '/bin/bash',
    })
    vi.mocked(settingsOpenFile).mockResolvedValue()
  })

  it('shows the app version for bug reports', async () => {
    render(SettingsPage)
    expect(await screen.findByText('CodeDesk 1.0.0')).toBeInTheDocument()
  })

  it('shows Terminal first and changes settings right away', async () => {
    render(SettingsPage)
    expect(screen.getByRole('heading', { name: 'Terminal' })).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Bigger' }))
    expect(settings.value.terminal.fontSize).toBe(DEFAULT_SETTINGS.terminal.fontSize + 1)
    expect(settingsSet).toHaveBeenCalledWith('terminal.fontSize', 14)
    await fireEvent.click(screen.getByRole('radio', { name: 'Bar' }))
    expect(settingsSet).toHaveBeenCalledWith('terminal.cursorStyle', 'bar')
    await fireEvent.click(screen.getByRole('switch', { name: 'Draw with the graphics card' }))
    expect(settingsSet).toHaveBeenCalledWith('terminal.gpu', false)
    await waitFor(() =>
      expect(screen.getByRole('option', { name: 'Ubuntu Mono' })).toBeInTheDocument(),
    )
  })

  it('switches sections and lists the shells', async () => {
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'Shell' }))
    expect(screen.getByRole('heading', { name: 'Shell' })).toBeInTheDocument()
    await waitFor(() =>
      expect(screen.getByRole('option', { name: 'Login shell (bash)' })).toBeInTheDocument(),
    )
    const select = screen.getByRole('combobox', { name: 'Default shell' })
    await fireEvent.change(select, { target: { value: '1' } })
    expect(settingsSet).toHaveBeenCalledWith('shell.defaultShell', '/usr/bin/fish')
  })

  it('notifications and accent color', async () => {
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'Notifications' }))
    await fireEvent.click(screen.getByRole('switch', { name: 'Sound' }))
    expect(settingsSet).toHaveBeenCalledWith('notifications.sound', true)
    await fireEvent.click(screen.getByRole('button', { name: 'Look' }))
    expect(screen.getByRole('radio', { name: 'Orange' })).toBeChecked()
    await fireEvent.click(screen.getByRole('radio', { name: 'Green' }))
    expect(settingsSet).toHaveBeenCalledWith('look.accent', 'green')
    expect(settings.value.look.accent).toBe('green')
  })

  it('agents: list, usage panel, Claude connect / disconnect, Codex usage', async () => {
    vi.mocked(agentsInstalled).mockResolvedValue([
      { id: 'claude', installed: true, version: '2.1.3', missing: null },
    ])
    usage.agents = [claude(false)]
    usage.asking = false
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'Agents' }))
    expect(await screen.findByText('✓ installed · v2.1.3')).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('switch', { name: 'Show usage panel' }))
    expect(settingsSet).toHaveBeenCalledWith('agents.usagePanel', false)
    await fireEvent.click(screen.getByRole('button', { name: 'Connect…' }))
    expect(usage.asking).toBe(true)
    await fireEvent.click(screen.getByRole('switch', { name: 'Codex usage' }))
    expect(settingsSet).toHaveBeenCalledWith('agents.codexUsage', false)

    vi.mocked(usageDisconnectClaude).mockResolvedValue([claude(false)])
    usage.agents = [claude(true)]
    await fireEvent.click(await screen.findByRole('button', { name: 'Disconnect' }))
    expect(usageDisconnectClaude).toHaveBeenCalled()
    expect(await screen.findByRole('button', { name: 'Connect…' })).toBeInTheDocument()
  })

  it('ssh: helper ask / always / never', async () => {
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'SSH' }))
    expect(screen.getByRole('radio', { name: 'Ask' })).toBeChecked()
    await fireEvent.click(screen.getByRole('radio', { name: 'Never' }))
    expect(settingsSet).toHaveBeenCalledWith('ssh.helperPolicy', 'never')
  })

  it('ssh: servers with the helper; Remove asks first and needs the connection', async () => {
    const prod = { hostId: 'h-prod' as HostId, name: 'prod', version: '0.6.0' }
    const dev = { hostId: 'h-dev' as HostId, name: 'dev', version: '0.5.0' }
    vi.mocked(sshHelperHosts).mockResolvedValue([dev, prod])
    ssh.applyState({
      connectionId: 'c-prod' as ConnectionId,
      hostId: prod.hostId,
      name: 'prod',
      state: { kind: 'connected' },
      helper: { kind: 'active' },
    })
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'SSH' }))
    expect(
      await screen.findByText('Helper installed in ~/.aterm · connect to dev to remove it'),
    ).toBeInTheDocument()
    const buttons = screen.getAllByRole('button', { name: 'Remove' })
    expect(buttons[0]).toBeDisabled()
    await fireEvent.click(buttons[1] as HTMLElement)
    const dialog = screen.getByRole('alertdialog', { name: 'Remove the helper from prod?' })
    vi.mocked(sshHelperHosts).mockResolvedValue([dev])
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Remove' }))
    expect(sshRemoveHelper).toHaveBeenCalledWith('c-prod', 'h-prod')
    await waitFor(() => expect(screen.getAllByRole('button', { name: 'Remove' })).toHaveLength(1))
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument()
  })

  it('ssh: a server that disconnects while Remove asks closes the question and says why', async () => {
    const prod = { hostId: 'h-prod' as HostId, name: 'prod', version: '0.6.0' }
    vi.mocked(sshHelperHosts).mockResolvedValue([prod])
    const connection = {
      connectionId: 'c-prod' as ConnectionId,
      hostId: prod.hostId,
      name: 'prod',
      helper: { kind: 'active' },
    } as const
    ssh.applyState({ ...connection, state: { kind: 'connected' } })
    const errors: string[] = []
    const onError = settings.onError
    settings.onError = (title) => errors.push(title)
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'SSH' }))
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove' }))
    const dialog = screen.getByRole('alertdialog', { name: 'Remove the helper from prod?' })
    ssh.applyState({ ...connection, state: { kind: 'disconnected', error: null } })
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Remove' }))
    expect(sshRemoveHelper).not.toHaveBeenCalled()
    expect(errors).toEqual(["Couldn't remove the helper from prod"])
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument()
    settings.onError = onError
  })

  it('opens the settings file', async () => {
    render(SettingsPage)
    await fireEvent.click(screen.getByRole('button', { name: 'Open settings file' }))
    expect(settingsOpenFile).toHaveBeenCalled()
  })
})
