import { describe, expect, it } from 'vitest'
import capabilitiesJson from '../../../src-tauri/capabilities/default.json?raw'

/**
 * Tauri blocks every core/plugin call that the capability file doesn't allow, and
 * the failure only shows up at runtime in the real app. This test lists what each
 * `lib/ipc` module needs, so a missing permission fails here instead.
 * (Regression: `onPtyExit` failed with "event.listen not allowed".)
 */
const REQUIRED_BY_MODULE: Record<string, string[]> = {
  'pty.ts (listen to pty://exit and pty://foreground)': [
    'core:event:allow-listen',
    'core:event:allow-unlisten',
  ],
  'window.ts (title bar)': [
    'core:window:allow-start-dragging',
    'core:window:allow-minimize',
    'core:window:allow-toggle-maximize',
    'core:window:allow-is-maximized',
    'core:window:allow-close',
  ],
  'opener.ts (web links)': ['opener:allow-open-url'],
  'clipboard.ts (copy / paste)': [
    'clipboard-manager:allow-read-text',
    'clipboard-manager:allow-write-text',
  ],
  'dialog.ts (folder picker)': ['dialog:allow-open'],
}

type Permission = string | { identifier: string; allow?: { url: string }[] }

const permissions = (JSON.parse(capabilitiesJson) as { permissions: Permission[] }).permissions
const identifiers = permissions.map((p) => (typeof p === 'string' ? p : p.identifier))

describe('capabilities/default.json', () => {
  for (const [module, required] of Object.entries(REQUIRED_BY_MODULE)) {
    it(`allows what ${module} needs`, () => {
      expect(identifiers).toEqual(expect.arrayContaining(required))
    })
  }

  it('allows only the open dialog (no save / message dialogs)', () => {
    expect(identifiers.filter((id) => id.startsWith('dialog:'))).toEqual(['dialog:allow-open'])
  })

  it('opens only http(s) links', () => {
    const opener = permissions.find(
      (p): p is Exclude<Permission, string> =>
        typeof p !== 'string' && p.identifier === 'opener:allow-open-url',
    )
    expect(opener?.allow?.map((a) => a.url).sort()).toEqual(['http://*', 'https://*'])
  })
})
