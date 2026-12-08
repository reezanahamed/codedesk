import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { agentChangedBy } from '../../lib/ipc/agents'
import { fsOpenExternal, fsReadFile, fsReadImage, type FileContent } from '../../lib/ipc/fs'
import type { ConnectionId, FolderRef } from '../../lib/ipc/types'
import { tabs } from '../../lib/stores/tabs.svelte'
import { viewer } from '../../lib/stores/viewer.svelte'
import ViewerPanel from './ViewerPanel.svelte'

vi.mock('../../lib/ipc/agents', () => ({ agentChangedBy: vi.fn(() => Promise.resolve([])) }))
vi.mock('../../lib/ipc/fs', () => ({
  fsReadFile: vi.fn(),
  fsReadImage: vi.fn(),
  fsOpenExternal: vi.fn(() => Promise.resolve()),
}))
vi.mock('../../lib/ipc/config', () => ({ configSet: vi.fn(() => Promise.resolve()) }))

const ROOT = '/home/me/shop'
const FOLDER: FolderRef = { location: { kind: 'local' }, root: ROOT }
const MB = 1024 * 1024

async function show(path: string, content: FileContent, size = 10) {
  vi.mocked(fsReadFile).mockResolvedValue({ version: { size, modifiedMs: 1 }, content })
  render(ViewerPanel)
  await viewer.open(FOLDER, path)
  return screen.findByRole('region', { name: 'Viewer' })
}

const text = (value: string, extra = {}): FileContent => ({
  kind: 'text',
  text: value,
  lossy: false,
  truncated: false,
  ...extra,
})

describe('ViewerPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    for (const tab of [...tabs.tabs]) tabs.close(tab.id)
    viewer.sync([])
    tabs.add(ROOT)
    URL.createObjectURL = vi.fn(() => 'blob:preview')
    URL.revokeObjectURL = vi.fn()
  })

  it('a file on a server says which server and folder (workflow 07)', async () => {
    const remote = { kind: 'remote', connectionId: 'c1' as ConnectionId } as const
    const server: FolderRef = { location: remote, root: '/var/www/shop' }
    tabs.add(server.root, remote, 'prod')
    vi.mocked(fsReadFile).mockResolvedValue({
      version: { size: 3, modifiedMs: 1 },
      content: text('a'),
    })
    render(ViewerPanel)
    await viewer.open(server, 'server.js')
    const panel = await screen.findByRole('region', { name: 'Viewer' })
    expect(panel).toHaveTextContent('On prod · /var/www/shop')
    // The system's apps can't open a server file.
    vi.mocked(fsReadFile).mockResolvedValue({
      version: { size: 3, modifiedMs: 1 },
      content: { kind: 'binary' },
    })
    await viewer.open(server, 'app.bin')
    expect(await screen.findByText(/apps here can't open it/)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Open with system app' })).toBeNull()
  })

  it('text: path, read-only, line numbers, not editable', async () => {
    const panel = await show('src/a.ts', text('const a = 1\nconst b = 2'))
    expect(panel).toHaveTextContent('src/a.ts')
    expect(panel).toHaveTextContent('read-only')
    const content = await screen.findByLabelText('src/a.ts')
    expect(content).toHaveTextContent('const a = 1')
    expect(content).toHaveAttribute('contenteditable', 'false')
    expect(panel.querySelectorAll('.cm-lineNumbers .cm-gutterElement').length).toBeGreaterThan(2)
  })

  it('Ctrl+F finds in the file, Escape closes', async () => {
    const panel = await show('a.txt', text('foo bar\nFoo'))
    await screen.findByLabelText('a.txt')
    await fireEvent.keyDown(panel, { code: 'KeyF', ctrlKey: true })
    const input = screen.getByRole('textbox', { name: 'Find in file' })
    await fireEvent.input(input, { target: { value: 'foo' } })
    expect(panel).toHaveTextContent('1 of 2')
    await fireEvent.keyDown(input, { key: 'Enter' })
    expect(panel).toHaveTextContent('2 of 2')
    expect(panel.querySelectorAll('.cm-find-match, .cm-find-active')).toHaveLength(2)
    await fireEvent.keyDown(input, { key: 'Escape' })
    expect(panel.querySelector('.cm-find-match')).toBeNull()
  })

  it('the find bar count follows a reload of the file', async () => {
    const panel = await show('a.txt', text('foo bar\nFoo'))
    await screen.findByLabelText('a.txt')
    await fireEvent.keyDown(panel, { code: 'KeyF', ctrlKey: true })
    const input = screen.getByRole('textbox', { name: 'Find in file' })
    await fireEvent.input(input, { target: { value: 'foo' } })
    expect(panel).toHaveTextContent('1 of 2')
    vi.mocked(fsReadFile).mockResolvedValue({
      version: { size: 20, modifiedMs: 2 },
      content: text('foo bar\nFoo\nfoo\nfoo'),
    })
    const file = viewer.file(FOLDER)
    if (file) await viewer.refresh(file)
    await vi.waitFor(() => expect(panel).toHaveTextContent('1 of 4'))
  })

  it('image: preview with size (screen 8)', async () => {
    vi.mocked(fsReadImage).mockResolvedValue(new ArrayBuffer(8))
    const panel = await show('assets/logo.png', { kind: 'image', mime: 'image/png' }, 18 * 1024)
    const image = await screen.findByRole('img', { name: 'Preview of logo.png' })
    Object.defineProperty(image, 'naturalWidth', { value: 512 })
    Object.defineProperty(image, 'naturalHeight', { value: 512 })
    await fireEvent.load(image)
    expect(panel).toHaveTextContent('logo.png · 512 × 512 · 18 KB')
  })

  it('broken image: falls back to "open with system app"', async () => {
    vi.mocked(fsReadImage).mockResolvedValue(new ArrayBuffer(8))
    await show('x.png', { kind: 'image', mime: 'image/png' })
    await fireEvent.error(await screen.findByRole('img'))
    expect(screen.getByText("This image can't be shown here")).toBeInTheDocument()
  })

  it('binary: message, size and system app (screen 9)', async () => {
    const panel = await show('assets/app.wasm', { kind: 'binary' }, 2.4 * MB)
    await screen.findByText("Binary file — can't show it as text")
    expect(panel).toHaveTextContent('app.wasm · 2.4 MB')
    await fireEvent.click(screen.getByRole('button', { name: 'Open with system app' }))
    expect(fsOpenExternal).toHaveBeenCalledWith(FOLDER, 'assets/app.wasm')
  })

  it('too large: asks, then shows the first part with a note (screen 10)', async () => {
    const panel = await show('orders.json', { kind: 'tooLarge' }, 48 * MB)
    await screen.findByText('This file is large (48 MB)')
    vi.mocked(fsReadFile).mockResolvedValue({
      version: { size: 48 * MB, modifiedMs: 1 },
      content: text('[1,', { truncated: true }),
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Show first 5 MB' }))
    await vi.waitFor(() => expect(panel).toHaveTextContent('Showing the first 5 MB of 48 MB'))
  })

  it('says which agent changed the file, and when', async () => {
    const minuteAgo = Date.now() - 61_000
    const panel = await show('src/a.ts', text('x'))
    expect(panel).not.toHaveTextContent('Changed by')
    vi.mocked(agentChangedBy).mockResolvedValueOnce(['claude', 'codex'])
    vi.mocked(fsReadFile).mockResolvedValue({
      version: { size: 1, modifiedMs: minuteAgo },
      content: text('y'),
    })
    await viewer.refresh(viewer.file(FOLDER)!)
    await vi.waitFor(() =>
      expect(panel).toHaveTextContent('Changed by claude or codex · 1 min ago'),
    )
  })

  it('says when the text is not valid UTF-8', async () => {
    const panel = await show('latin1.txt', text('caf�', { lossy: true }))
    await vi.waitFor(() => expect(panel).toHaveTextContent('Not valid UTF-8'))
  })
})
