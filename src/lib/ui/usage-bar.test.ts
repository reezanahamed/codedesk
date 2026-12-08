import { render, screen } from '@testing-library/svelte'
import { describe, expect, it } from 'vitest'
import { usageLevel } from './usage-level'
import UsageBar from './UsageBar.svelte'

describe('usageLevel (ui-spec §5.4 thresholds)', () => {
  it.each([
    [0, 'normal'],
    [69, 'normal'],
    [70, 'warning'],
    [89, 'warning'],
    [90, 'danger'],
    [100, 'danger'],
  ] as const)('%i%% → %s', (percent, level) => {
    expect(usageLevel(percent)).toBe(level)
  })
})

describe('UsageBar', () => {
  it('shows percent, reset time and a meter with the right level', () => {
    const { container } = render(UsageBar, {
      owner: 'claude',
      label: '5h',
      percent: 72,
      note: 'resets in 1h',
    })
    expect(screen.getByText('72%')).toBeInTheDocument()
    expect(screen.getByText('resets in 1h')).toBeInTheDocument()
    expect(screen.getByRole('meter', { name: 'claude 5h usage' })).toHaveAttribute(
      'aria-valuenow',
      '72',
    )
    expect(container.querySelector('.level-warning')).not.toBeNull()
  })

  it('clamps out-of-range values', () => {
    render(UsageBar, { owner: 'codex', label: 'week', percent: 140, note: '' })
    expect(screen.getByText('100%')).toBeInTheDocument()
  })

  it('shows a dash when the number is not known', () => {
    render(UsageBar, { owner: 'codex', label: '5h', percent: null, note: 'has reset' })
    expect(screen.getByText('–')).toBeInTheDocument()
    expect(screen.getByRole('meter')).toHaveAttribute('aria-valuetext', 'not known')
  })
})
