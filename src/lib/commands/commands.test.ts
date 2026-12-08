import { describe, expect, it, vi } from 'vitest'
import { isAllowedAppShortcut, matchesShortcut, parseShortcut } from './keybindings'
import { CommandRegistry } from './registry'

function key(code: string, mods: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', { code, ...mods })
}

describe('keybindings', () => {
  it('parses modifiers and keys into codes', () => {
    expect(parseShortcut('Ctrl+Shift+B')).toEqual({
      ctrl: true,
      shift: true,
      alt: false,
      meta: false,
      code: 'KeyB',
    })
    expect(parseShortcut('Ctrl+Shift+\\').code).toBe('Backslash')
    expect(parseShortcut('Alt+1').code).toBe('Digit1')
    expect(parseShortcut('Ctrl+,').code).toBe('Comma')
  })

  it('rejects unknown keys and modifiers', () => {
    expect(() => parseShortcut('Hyper+B')).toThrow()
    expect(() => parseShortcut('Ctrl+F13')).toThrow()
  })

  it('matches only the exact modifiers', () => {
    const spec = parseShortcut('Ctrl+Shift+B')
    expect(matchesShortcut(spec, key('KeyB', { ctrlKey: true, shiftKey: true }))).toBe(true)
    expect(matchesShortcut(spec, key('KeyB', { ctrlKey: true }))).toBe(false)
    expect(
      matchesShortcut(spec, key('KeyB', { ctrlKey: true, shiftKey: true, altKey: true })),
    ).toBe(false)
  })

  it('matches Ctrl+Shift+\\ by physical key even though Shift changes the character', () => {
    const spec = parseShortcut('Ctrl+Shift+\\')
    const event = new KeyboardEvent('keydown', {
      code: 'Backslash',
      key: '|',
      ctrlKey: true,
      shiftKey: true,
    })
    expect(matchesShortcut(spec, event)).toBe(true)
  })

  it('forbids plain Ctrl+letter and Ctrl+\\ (terminal keys)', () => {
    expect(isAllowedAppShortcut(parseShortcut('Ctrl+B'))).toBe(false)
    expect(isAllowedAppShortcut(parseShortcut('Ctrl+\\'))).toBe(false)
    expect(isAllowedAppShortcut(parseShortcut('Ctrl+Shift+B'))).toBe(true)
    expect(isAllowedAppShortcut(parseShortcut('Ctrl+Tab'))).toBe(true)
    expect(isAllowedAppShortcut(parseShortcut('Ctrl+,'))).toBe(true)
    expect(isAllowedAppShortcut(parseShortcut('Alt+1'))).toBe(true)
  })
})

describe('CommandRegistry', () => {
  it('runs a command from its shortcut', () => {
    const registry = new CommandRegistry()
    const run = vi.fn()
    registry.register({ id: 'a', title: 'A', shortcut: 'Ctrl+Shift+B', run })
    expect(registry.handleKeydown(key('KeyB', { ctrlKey: true, shiftKey: true }))).toBe(true)
    expect(run).toHaveBeenCalledOnce()
    expect(registry.handleKeydown(key('KeyB', { ctrlKey: true }))).toBe(false)
  })

  it('does not re-run on auto-repeat but still swallows the key', () => {
    const registry = new CommandRegistry()
    const run = vi.fn()
    registry.register({ id: 'a', title: 'A', shortcut: 'Ctrl+Shift+B', run })
    const handled = registry.handleKeydown(
      key('KeyB', { ctrlKey: true, shiftKey: true, repeat: true }),
    )
    expect(run).not.toHaveBeenCalled()
    expect(handled).toBe(true)
  })

  it('runs by id and reports the shortcut', () => {
    const registry = new CommandRegistry()
    const run = vi.fn()
    registry.register({ id: 'a', title: 'A', shortcut: 'Ctrl+Shift+B', run })
    expect(registry.run('a')).toBe(true)
    expect(registry.run('missing')).toBe(false)
    expect(registry.shortcutOf('a')).toBe('Ctrl+Shift+B')
    expect(run).toHaveBeenCalledOnce()
  })

  it('refuses duplicate ids, duplicate shortcuts and terminal keys', () => {
    const registry = new CommandRegistry()
    registry.register({ id: 'a', title: 'A', shortcut: 'Ctrl+Shift+B', run: () => {} })
    expect(() => registry.register({ id: 'a', title: 'A2', run: () => {} })).toThrow(/already/)
    expect(() =>
      registry.register({ id: 'b', title: 'B', shortcut: 'Ctrl+Shift+B', run: () => {} }),
    ).toThrow(/used by/)
    expect(() =>
      registry.register({ id: 'c', title: 'C', shortcut: 'Ctrl+O', run: () => {} }),
    ).toThrow(/reserved/)
  })

  it('unregister removes the command', () => {
    const registry = new CommandRegistry()
    const off = registry.register({ id: 'a', title: 'A', run: () => {} })
    off()
    expect(registry.get('a')).toBeUndefined()
  })
})
