import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import { foldersOpenServer, foldersRecentServers } from '../../lib/ipc/folders'
import { sshFolders, sshHome, type ConnectionInfo } from '../../lib/ipc/ssh'
import type { ConnectionId, HostId } from '../../lib/ipc/types'
import { serverFolders } from '../../lib/stores/server-folders.svelte'
import { ssh } from '../../lib/stores/ssh.svelte'
import { tabs } from '../../lib/stores/tabs.svelte'
import SshDialogs from './SshDialogs.svelte'

vi.mock('../../lib/ipc/ssh', async (original) => ({
  ...(await original<object>()),
  sshHome: vi.fn(),
  sshFolders: vi.fn(),
}))
vi.mock('../../lib/ipc/folders', () => ({
  foldersOpenServer: vi.fn(),
  foldersRecentServers: vi.fn(),
}))

const ID = 'c' as ConnectionId
const HOST = 'h' as HostId
const REMOTE = { kind: 'remote', connectionId: ID } as const
const PROD: ConnectionInfo = {
  connectionId: ID,
  hostId: HOST,
  name: 'prod',
  state: { kind: 'connected' },
  helper: { kind: 'active' },
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })

beforeEach(() => {
  vi.clearAllMocks()
  for (const tab of [...tabs.tabs]) tabs.close(tab.id)
  serverFolders.cancel()
  ssh.applyState(PROD)
  vi.mocked(sshHome).mockResolvedValue('/home/dev')
  vi.mocked(sshFolders).mockImplementation(async (_id, path) => {
    const canonical = path.replace(/\/+$/, '') || '/'
    return { path: canonical, folders: canonical === '/var/www' ? ['blog', 'shop'] : [] }
  })
  vi.mocked(foldersRecentServers).mockResolvedValue([
    { hostId: HOST, path: '/home/dev/api', openedAt: Date.now() },
  ])
  vi.mocked(foldersOpenServer).mockResolvedValue([])
})

it('screen 19: path, recent on this server, folders in the path; a folder opens on to type', async () => {
  render(SshDialogs)
  await serverFolders.start({ location: REMOTE, folder: '/var/www' })
  expect(await screen.findByRole('dialog', { name: 'Open folder on prod' })).toBeTruthy()
  expect(screen.getByLabelText<HTMLInputElement>('Folder path').value).toBe('/var/www/')
  expect(await screen.findByText('Recent on this server')).toBeTruthy()
  expect(button(/\/home\/dev\/api/)).toBeTruthy()
  expect(screen.getByText('Folders in /var/www/')).toBeTruthy()
  await fireEvent.click(button('shop/'))
  expect(screen.getByLabelText<HTMLInputElement>('Folder path').value).toBe('/var/www/shop/')
  expect(await screen.findByText('No folders here')).toBeTruthy()
})

it('Enter opens the typed folder in a new server tab; a recent folder opens with a click', async () => {
  render(SshDialogs)
  await serverFolders.start({ location: REMOTE, folder: '/var/www' })
  const input = await screen.findByLabelText('Folder path')
  await fireEvent.keyDown(input, { key: 'Enter' })
  await vi.waitFor(() => expect(tabs.active?.folder).toBe('/var/www'))
  expect(screen.queryByRole('dialog')).toBeNull()

  await serverFolders.start({ location: REMOTE, folder: null })
  await fireEvent.click(await screen.findByRole('button', { name: /\/home\/dev\/api/ }))
  await vi.waitFor(() => expect(tabs.active?.folder).toBe('/home/dev/api'))
  expect(tabs.active).toMatchObject({ location: REMOTE, server: 'prod' })
})
