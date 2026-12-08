import { describe, expect, it } from 'vitest'
import type { SessionId } from '../ipc/types'
import { tabFolderName, tabLabel, tabPlace, TabsStore } from './tabs.svelte'

const HOME = '/home/me'
const sid = (n: number) => `00000000-0000-4000-8000-00000000000${n}` as SessionId

function storeWith(...folders: (string | null)[]): TabsStore {
  const store = new TabsStore()
  for (const folder of folders) store.add(folder)
  return store
}

describe('tab labels', () => {
  const base = { name: null, program: null, title: null, folder: `${HOME}/projects/shop` }

  it('uses <program> · <folder>, ~ for home and no folder', () => {
    expect(tabLabel({ ...base, program: 'claude' }, HOME)).toBe('claude · shop')
    expect(tabLabel({ ...base, program: 'bash', folder: null }, HOME)).toBe('bash · ~')
    expect(tabLabel({ ...base, program: 'bash', folder: HOME }, HOME)).toBe('bash · ~')
    expect(tabFolderName({ folder: '/srv/api-server' }, HOME)).toBe('api-server')
    // On a server (workflow 07): `host:folder`, just the host in its home.
    const server = { ...base, server: 'prod', program: 'claude' }
    expect(tabLabel({ ...server, folder: '/var/www/shop' }, '/home/dev')).toBe('claude · prod:shop')
    expect(tabLabel({ ...server, folder: '/home/dev' }, '/home/dev')).toBe('claude · prod')
    expect(tabLabel({ ...server, folder: null }, null)).toBe('claude · prod')
    expect(tabPlace({ ...server, folder: '/var/www/shop' }, '/home/dev')).toBe('prod:/var/www/shop')
    expect(tabPlace({ ...server, folder: '/home/dev/api' }, '/home/dev')).toBe('prod:~/api')
    expect(tabPlace({ ...server, folder: null }, null)).toBe('prod:~')
  })

  it('priority: renamed → program → OSC title → shell placeholder', () => {
    const all = { ...base, name: 'My tab', program: 'vim', title: 'notes.txt - VIM' }
    expect(tabLabel(all, HOME)).toBe('My tab')
    expect(tabLabel({ ...all, name: null }, HOME)).toBe('vim · shop')
    expect(tabLabel({ ...all, name: null, program: null }, HOME)).toBe('notes.txt - VIM')
    expect(tabLabel(base, HOME)).toBe('shell · shop')
  })
})

describe('TabsStore', () => {
  it('starts empty on the welcome screen', () => {
    const store = new TabsStore()
    expect(store.tabs).toHaveLength(0)
    expect(store.showWelcome).toBe(true)
  })

  it('add puts the tab last, selects it, gives each tab its own folder', () => {
    const store = storeWith('/a', null, '/b')
    expect(store.tabs.map((t) => t.folder)).toEqual(['/a', null, '/b'])
    expect(store.active?.folder).toBe('/b')
    expect(store.showWelcome).toBe(false)
    expect(new Set(store.tabs.map((t) => t.id)).size).toBe(3)
  })

  it('switches by id, index and next/previous with wrap-around', () => {
    const store = storeWith('/a', '/b', '/c')
    const [a, b, c] = store.tabs
    store.select(a!.id)
    expect(store.active?.id).toBe(a!.id)
    store.selectNext(-1)
    expect(store.active?.id).toBe(c!.id)
    store.selectNext(1)
    expect(store.active?.id).toBe(a!.id)
    store.selectIndex(1)
    expect(store.active?.id).toBe(b!.id)
    store.selectIndex(8) // Alt+9 with only 3 tabs: nothing happens
    expect(store.active?.id).toBe(b!.id)
  })

  it('settings open as a tab; selecting a terminal hides it, closing removes it', () => {
    const store = storeWith('/a')
    store.openWelcome()
    store.openSettings()
    expect(store.showWelcome).toBe(false)
    expect([store.settingsOpen, store.settingsActive]).toEqual([true, true])
    store.selectIndex(0)
    expect([store.settingsOpen, store.settingsActive]).toEqual([true, false])
    store.openSettings()
    store.add('/b')
    expect(store.settingsActive).toBe(false)
    store.closeSettings()
    expect([store.settingsOpen, store.settingsActive]).toEqual([false, false])
  })

  it('settings work without a terminal tab; closing them goes back to welcome', () => {
    const store = new TabsStore()
    expect(store.showWelcome).toBe(true)
    store.openSettings()
    expect(store.showWelcome).toBe(false)
    store.closeSettings()
    expect(store.showWelcome).toBe(true)
  })

  it('selecting a tab leaves a requested welcome screen', () => {
    const store = storeWith('/a')
    store.openWelcome()
    expect(store.showWelcome).toBe(true)
    store.selectIndex(0)
    expect(store.showWelcome).toBe(false)
  })

  it('closing the active tab selects its neighbour; closing the last shows welcome', () => {
    const store = storeWith('/a', '/b', '/c')
    const [a, b, c] = store.tabs
    store.select(b!.id)
    store.close(b!.id)
    expect(store.active?.id).toBe(c!.id)
    store.close(c!.id)
    expect(store.active?.id).toBe(a!.id)
    store.close(a!.id)
    expect(store.activeId).toBeNull()
    expect(store.showWelcome).toBe(true)
  })

  it('closing an inactive tab keeps the active one', () => {
    const store = storeWith('/a', '/b')
    const [a, b] = store.tabs
    store.close(a!.id)
    expect(store.active?.id).toBe(b!.id)
  })

  it('reorders tabs, but bySeq keeps creation order (terminals never move)', () => {
    const store = storeWith('/a', '/b', '/c')
    const [a, b, c] = store.tabs
    store.move(a!.id, 2)
    expect(store.tabs.map((t) => t.id)).toEqual([b!.id, c!.id, a!.id])
    store.move(a!.id, -5)
    expect(store.tabs.map((t) => t.id)).toEqual([a!.id, b!.id, c!.id])
    store.move(c!.id, 1)
    expect(store.tabs.map((t) => t.folder)).toEqual(['/a', '/c', '/b'])
    expect(store.bySeq.map((t) => t.folder)).toEqual(['/a', '/b', '/c'])
  })

  it('rename trims; empty goes back to the automatic label', () => {
    const store = storeWith('/a')
    const id = store.tabs[0]!.id
    store.rename(id, '  build  ')
    expect(store.get(id)?.name).toBe('build')
    store.rename(id, '   ')
    expect(store.get(id)?.name).toBeNull()
  })

  it('foreground changes update the matching tab only', () => {
    const store = storeWith('/a', '/b')
    const [a, b] = store.tabs
    store.setSession(a!.id, sid(1))
    store.setSession(b!.id, sid(2))
    store.applyForeground({
      sessionId: sid(1),
      process: { pid: 5, name: 'claude', isShell: false },
    })
    expect(store.get(a!.id)).toMatchObject({ program: 'claude', busy: true })
    expect(store.get(b!.id)).toMatchObject({ program: null, busy: false })
    store.applyForeground({ sessionId: sid(1), process: { pid: 1, name: 'bash', isShell: true } })
    expect(store.get(a!.id)).toMatchObject({ program: 'bash', busy: false })
    store.applyForeground({ sessionId: sid(9), process: null }) // unknown session: ignored
  })

  it('a new session (restart) forgets the old program and title', () => {
    const store = storeWith('/a')
    const id = store.tabs[0]!.id
    store.setSession(id, sid(1))
    store.applyForeground({ sessionId: sid(1), process: { pid: 5, name: 'vim', isShell: false } })
    store.setTitle(id, 'notes - VIM')
    store.setSession(id, sid(2))
    expect(store.get(id)).toMatchObject({
      sessionId: sid(2),
      program: null,
      busy: false,
      title: null,
    })
  })
})
