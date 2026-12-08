import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConnectionId } from '../ipc/types'
import { debounce } from './debounce'
import { folderKey, isLocal } from './folder-ref'
import { asDir, childDir, expandServerPath, parentDir, splitTyped } from './server-path'
import { formatBytes, formatTokens } from './format'
import { clamp } from './math'
import { childPath, displayPath, expandHome, folderName, joinPath, parentPath } from './paths'
import { secondsLeft, timeAgo, timeUntil } from './time'

describe('clamp', () => {
  it('keeps values inside the range', () => {
    expect(clamp(5, 0, 10)).toBe(5)
    expect(clamp(-1, 0, 10)).toBe(0)
    expect(clamp(11, 0, 10)).toBe(10)
  })

  it('prefers min when the range is empty', () => {
    expect(clamp(5, 8, 4)).toBe(8)
  })
})

describe('debounce', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('runs once with the last arguments after the wait', () => {
    const fn = vi.fn()
    const d = debounce(fn, 100)
    d(1)
    d(2)
    vi.advanceTimersByTime(99)
    expect(fn).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(fn).toHaveBeenCalledExactlyOnceWith(2)
  })

  it('flush runs now, cancel drops the call', () => {
    const fn = vi.fn()
    const d = debounce(fn, 100)
    d('a')
    d.flush()
    expect(fn).toHaveBeenCalledWith('a')
    d('b')
    d.cancel()
    vi.advanceTimersByTime(200)
    expect(fn).toHaveBeenCalledTimes(1)
  })
})

describe('paths', () => {
  it('shows paths under home with ~', () => {
    expect(displayPath('/home/me/projects/shop', '/home/me')).toBe('~/projects/shop')
    expect(displayPath('/home/me', '/home/me/')).toBe('~')
    expect(displayPath('/home/meow/x', '/home/me')).toBe('/home/meow/x')
    expect(displayPath('/srv/app', null)).toBe('/srv/app')
  })

  it('folderName takes the last part', () => {
    expect(folderName('~/projects/shop')).toBe('shop')
    expect(folderName('prod-server:/var/www/shop')).toBe('shop')
    expect(folderName('/home/me/backup:2026')).toBe('backup:2026')
    expect(folderName('~')).toBe('~')
    expect(folderName('/')).toBe('/')
    expect(folderName(null)).toBe('~')
  })
})

describe('timeAgo', () => {
  const now = Date.UTC(2026, 11, 1, 12)
  const ago = (ms: number) => timeAgo(now - ms, now)
  it('uses short words like the mockup', () => {
    expect(ago(10_000)).toBe('just now')
    expect(ago(5 * 60_000)).toBe('5 min ago')
    expect(ago(60 * 60_000)).toBe('1 hour ago')
    expect(ago(2 * 3_600_000)).toBe('2 hours ago')
    expect(ago(30 * 3_600_000)).toBe('yesterday')
    expect(ago(3 * 86_400_000)).toBe('3 days ago')
    expect(ago(-5000)).toBe('just now')
    expect(ago(40 * 86_400_000)).toBe(new Date(now - 40 * 86_400_000).toLocaleDateString())
  })
})

describe('timeUntil', () => {
  const now = new Date(2026, 11, 2, 12).getTime() // A Wednesday, local time.
  const until = (ms: number) => timeUntil(now + ms, now)
  it('uses short words like the mockup', () => {
    expect(until(-1)).toBe('in 1m')
    expect(until(20 * 60_000)).toBe('in 20m')
    expect(until(59.5 * 60_000)).toBe('in 1h 00m')
    expect(until(80 * 60_000)).toBe('in 1h 20m')
    expect(until(185 * 60_000)).toBe('in 3h 05m')
    expect(until(3 * 86_400_000 - 3 * 3_600_000)).toBe('Sat 09:00')
    expect(until(20 * 86_400_000)).toBe(new Date(now + 20 * 86_400_000).toLocaleDateString())
  })
})

describe('relative paths', () => {
  it('childPath / parentPath / joinPath', () => {
    expect(childPath('', 'src')).toBe('src')
    expect(childPath('src', 'a.ts')).toBe('src/a.ts')
    expect(parentPath('src/auth/a.ts')).toBe('src/auth')
    expect(parentPath('a.ts')).toBe('')
    expect(joinPath('/p', '')).toBe('/p')
    expect(joinPath('/p', 'src/a.ts')).toBe('/p/src/a.ts')
    expect(joinPath('/', 'etc')).toBe('/etc')
  })
})

describe('formatBytes', () => {
  it('matches the mockups', () => {
    expect(
      [0, 900, 18 * 1024, 2.4 * 1024 ** 2, 5 * 1024 ** 2, 48 * 1024 ** 2].map(formatBytes),
    ).toEqual(['0 B', '900 B', '18 KB', '2.4 MB', '5 MB', '48 MB'])
  })
})

describe('expandHome', () => {
  it('is the opposite of displayPath', () => {
    expect(expandHome('~/shop/a.ts', '/home/me')).toBe('/home/me/shop/a.ts')
    expect(expandHome('src/a.ts', '/home/me')).toBe('src/a.ts')
    expect(expandHome('~/a', null)).toBe('~/a')
  })
})

describe('formatTokens', () => {
  it('is short, with one decimal at most', () => {
    expect(
      [0, 685, 37_000, 98_900, 867_700, 999_960, 1_000_000, 1_250_000].map(formatTokens),
    ).toEqual(['0', '685', '37K', '98.9K', '867.7K', '1M', '1M', '1.3M'])
  })
})

describe('folderKey', () => {
  it('tells the same path at different places apart', () => {
    const root = '/srv/shop'
    const server = (id: string) =>
      folderKey({ location: { kind: 'remote', connectionId: id as ConnectionId }, root })
    const keys = [folderKey({ location: { kind: 'local' }, root }), server('a'), server('b')]
    expect(new Set(keys).size).toBe(3)
    expect(server('a')).toBe(server('a'))
    expect(isLocal({ location: { kind: 'local' }, root })).toBe(true)
    expect(isLocal({ location: { kind: 'remote', connectionId: 'a' as ConnectionId }, root })).toBe(
      false,
    )
  })
})

describe('server paths (folder picker)', () => {
  it('expands ~ and relative paths with the server home', () => {
    expect(expandServerPath('/var/www', '/home/dev')).toBe('/var/www')
    expect(expandServerPath(' ~ ', '/home/dev')).toBe('/home/dev/')
    expect(expandServerPath('~/api', '/home/dev')).toBe('/home/dev/api')
    expect(expandServerPath('api', '/home/dev/')).toBe('/home/dev/api')
  })

  it('splits the folder and the start of a name', () => {
    expect(splitTyped('/var/ww')).toEqual({ dir: '/var/', start: 'ww' })
    expect(splitTyped('/var/www/')).toEqual({ dir: '/var/www/', start: '' })
  })

  it('goes up and down', () => {
    expect(parentDir('/var/www/')).toBe('/var/')
    expect(parentDir('/var')).toBe('/')
    expect(parentDir('/')).toBe('/')
    expect(childDir('/var', 'www')).toBe('/var/www/')
    expect(childDir('/', 'srv')).toBe('/srv/')
    expect(asDir('/var')).toBe('/var/')
    expect(asDir('/')).toBe('/')
  })
})

describe('secondsLeft', () => {
  it('counts whole seconds up, and at least 1', () => {
    expect(secondsLeft(10_000, 7_100)).toBe(3)
    expect(secondsLeft(10_000, 10_500)).toBe(1)
  })
})
