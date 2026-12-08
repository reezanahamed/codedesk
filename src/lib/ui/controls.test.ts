import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import Select from './Select.svelte'
import Stepper from './Stepper.svelte'
import Swatches from './Swatches.svelte'
import Switch from './Switch.svelte'

describe('Switch', () => {
  it('shows its state and flips on click', async () => {
    const onchange = vi.fn()
    render(Switch, { label: 'Sound', checked: false, onchange })
    const control = screen.getByRole('switch', { name: 'Sound' })
    expect(control).toHaveAttribute('aria-checked', 'false')
    await fireEvent.click(control)
    expect(onchange).toHaveBeenCalledWith(true)
  })
})

describe('Stepper', () => {
  it('steps within the limits, by buttons and arrow keys', async () => {
    const onchange = vi.fn()
    render(Stepper, { label: 'Font size', value: 24, min: 10, max: 24, onchange })
    expect(screen.getByRole('button', { name: 'Bigger' })).toBeDisabled()
    await fireEvent.click(screen.getByRole('button', { name: 'Smaller' }))
    expect(onchange).toHaveBeenLastCalledWith(23)
    const value = screen.getByRole('spinbutton', { name: 'Font size' })
    await fireEvent.keyDown(value, { key: 'ArrowUp' })
    expect(onchange).toHaveBeenCalledTimes(1)
    await fireEvent.keyDown(value, { key: 'ArrowDown' })
    expect(onchange).toHaveBeenLastCalledWith(23)
  })
})

describe('Select', () => {
  it('shows the value and gives back the picked one with its type', async () => {
    const onchange = vi.fn()
    const options = [
      { value: 1_000, label: '1,000 lines' },
      { value: 10_000, label: '10,000 lines' },
    ]
    render(Select, { label: 'History', options, value: 10_000, onchange })
    const select = screen.getByRole('combobox', { name: 'History' }) as HTMLSelectElement
    expect(select.selectedOptions[0]?.textContent).toBe('10,000 lines')
    await fireEvent.change(select, { target: { value: '0' } })
    expect(onchange).toHaveBeenCalledWith(1_000)
  })
})

describe('Swatches', () => {
  it('marks the picked color and picks another', async () => {
    const onchange = vi.fn()
    const options = [
      { value: 'orange', label: 'Orange', color: 'var(--accent-orange)' },
      { value: 'blue', label: 'Blue', color: 'var(--accent-blue)' },
    ]
    render(Swatches, { label: 'Accent color', options, value: 'orange', onchange })
    expect(screen.getByRole('radio', { name: 'Orange' })).toBeChecked()
    await fireEvent.click(screen.getByRole('radio', { name: 'Blue' }))
    expect(onchange).toHaveBeenCalledWith('blue')
  })
})
