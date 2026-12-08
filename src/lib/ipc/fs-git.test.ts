import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  FS_CHANGED_EVENT,
  FS_COMMANDS,
  fsFindFiles,
  fsListDir,
  fsOpenExternal,
  fsReadFile,
  fsReadImage,
  fsReveal,
  fsUnwatch,
  fsWatch,
  fsWatchDirs,
  onFsChanged,
} from './fs'
import { GIT_COMMANDS, GIT_STATUS_EVENT, gitStatus, onGitStatus } from './git'
import type { ConnectionId, FolderRef, WatchId } from './types'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))
const invokeMock = vi.mocked(invoke)
const listenMock = vi.mocked(listen)
const WATCH = 'w-1' as WatchId
const HERE = { kind: 'local' } as const
const P: FolderRef = { location: HERE, root: '/p' }

describe('ipc/fs + ipc/git', () => {
  beforeEach(() => {
    invokeMock.mockReset()
    listenMock.mockReset()
  })

  it('calls the fs_* commands with their arguments', async () => {
    invokeMock.mockResolvedValue({ watchId: WATCH, root: '/p', watchError: null })
    await expect(fsWatch(P)).resolves.toEqual({ watchId: WATCH, root: '/p', watchError: null })
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.watch, { location: HERE, root: '/p' })

    invokeMock.mockResolvedValue(undefined)
    await fsWatchDirs(WATCH, ['src'])
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.watchDirs, {
      watchId: WATCH,
      dirs: ['src'],
    })
    const version = { size: 1, modifiedMs: 2 }
    await fsReadFile(P, 'a.ts', 'whole', version)
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.readFile, {
      location: HERE,
      root: '/p',
      path: 'a.ts',
      mode: 'whole',
      known: version,
    })
    await fsReadImage(P, 'a.png')
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.readImage, {
      location: HERE,
      root: '/p',
      path: 'a.png',
    })
    await fsOpenExternal(P, 'a.bin')
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.openExternal, {
      location: HERE,
      root: '/p',
      path: 'a.bin',
    })
    await fsFindFiles(P, ['a.ts'])
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.findFiles, {
      location: HERE,
      root: '/p',
      paths: ['a.ts'],
    })
    await fsUnwatch(WATCH)
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.unwatch, { watchId: WATCH })
    await fsReveal(P, 'src/a.ts')
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.reveal, {
      location: HERE,
      root: '/p',
      path: 'src/a.ts',
    })

    invokeMock.mockResolvedValue({ entries: [{ name: 'src', kind: 'dir' }] })
    await expect(fsListDir(P, '')).resolves.toEqual({ entries: [{ name: 'src', kind: 'dir' }] })
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.listDir, {
      location: HERE,
      root: '/p',
      path: '',
    })
  })

  it('names the server of a folder on a server', async () => {
    invokeMock.mockResolvedValue({ entries: [] })
    const location = { kind: 'remote', connectionId: 'c-1' as ConnectionId } as const
    await fsListDir({ location, root: '/srv/shop' }, 'src')
    expect(invokeMock).toHaveBeenLastCalledWith(FS_COMMANDS.listDir, {
      location,
      root: '/srv/shop',
      path: 'src',
    })
  })

  it('calls git_status and passes errors through as AppError', async () => {
    invokeMock.mockResolvedValue({
      repo: false,
      branch: null,
      marks: {},
      ignored: [],
      truncated: false,
    })
    await gitStatus(P)
    expect(invokeMock).toHaveBeenLastCalledWith(GIT_COMMANDS.status, { location: HERE, root: '/p' })

    const error = { code: 'fs_root_not_open', message: "this folder isn't open in any tab" }
    invokeMock.mockRejectedValue(error)
    await expect(fsListDir({ location: HERE, root: '/x' }, '')).rejects.toEqual(error)
  })

  it('listens to fs://changed and git://status payloads', async () => {
    const stop = vi.fn()
    listenMock.mockResolvedValue(stop)
    const fsHandler = vi.fn()
    const gitHandler = vi.fn()
    await expect(onFsChanged(fsHandler)).resolves.toBe(stop)
    await onGitStatus(gitHandler)
    const [fsCall, gitCall] = listenMock.mock.calls
    expect(fsCall?.[0]).toBe(FS_CHANGED_EVENT)
    expect(gitCall?.[0]).toBe(GIT_STATUS_EVENT)
    const fire = (call: unknown[] | undefined, payload: unknown) =>
      (call?.[1] as (event: { payload: unknown }) => void)({ payload })
    fire(fsCall, { watchId: WATCH, dirs: [''], rescan: false })
    expect(fsHandler).toHaveBeenCalledWith({ watchId: WATCH, dirs: [''], rescan: false })
    fire(gitCall, { watchId: WATCH, status: { repo: true } })
    expect(gitHandler).toHaveBeenCalledWith({ watchId: WATCH, status: { repo: true } })
  })
})
