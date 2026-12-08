import { describe, expect, it } from 'vitest'
import { fontOptions, scrollbackOptions, shellOptions, shellsHint } from './options'

const choices = {
  fonts: ['JetBrains Mono', 'Ubuntu Mono'],
  shells: [
    { name: 'bash', path: '/bin/bash' },
    { name: 'zsh', path: '/usr/bin/zsh' },
  ],
  loginShell: '/usr/bin/zsh',
}

describe('settings options', () => {
  it('fonts: the installed ones, plus the one in use if no list has it', () => {
    expect(fontOptions(choices.fonts, 'Ubuntu Mono').map((o) => o.value)).toEqual([
      'JetBrains Mono',
      'Ubuntu Mono',
    ])
    expect(fontOptions([], 'Hack').map((o) => o.value)).toEqual(['Hack'])
  })

  it('history: fixed choices in order, a hand-written value fits in', () => {
    expect(scrollbackOptions(10_000).map((o) => o.label)).toEqual([
      '1,000 lines',
      '5,000 lines',
      '10,000 lines',
      '50,000 lines',
      '100,000 lines',
    ])
    expect(scrollbackOptions(2_500).map((o) => o.value)).toEqual([
      1_000, 2_500, 5_000, 10_000, 50_000, 100_000,
    ])
  })

  it('shells: login shell first, then /etc/shells', () => {
    expect(shellOptions(choices, '')).toEqual([
      { value: '', label: 'Login shell (zsh)' },
      { value: '/bin/bash', label: 'bash  /bin/bash' },
      { value: '/usr/bin/zsh', label: 'zsh  /usr/bin/zsh' },
    ])
    expect(shellOptions(null, '/opt/fish').map((o) => o.value)).toEqual(['/opt/fish', ''])
    expect(shellOptions(null, '')[0]?.label).toBe('Login shell')
  })

  it('shell hint names what was found', () => {
    expect(shellsHint(choices)).toBe('For new tabs on this computer. Found: bash, zsh')
    expect(shellsHint(null)).toBe('For new tabs on this computer')
  })
})
