import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import { SPLITTER_KEY_STEP, SPLITTER_KEY_STEP_LARGE } from '../constants'
import { dragResize, keyResize } from './splitter'
import Splitter from './Splitter.svelte'

const range = { value: 300, min: 200, max: 400 }

describe('dragResize', () => {
  it('grows a start-side panel when dragging right, clamped', () => {
    expect(dragResize(300, 50, { ...range, side: 'start' })).toBe(350)
    expect(dragResize(300, 500, { ...range, side: 'start' })).toBe(400)
    expect(dragResize(300, -500, { ...range, side: 'start' })).toBe(200)
  })

  it('grows an end-side panel when dragging left', () => {
    expect(dragResize(300, -50, { ...range, side: 'end' })).toBe(350)
  })
})

describe('keyResize', () => {
  it('arrows step toward the arrow, Shift steps bigger', () => {
    expect(keyResize('ArrowRight', false, { ...range, side: 'start' })).toBe(
      300 + SPLITTER_KEY_STEP,
    )
    expect(keyResize('ArrowLeft', true, { ...range, side: 'start' })).toBe(
      300 - SPLITTER_KEY_STEP_LARGE,
    )
    expect(keyResize('ArrowLeft', false, { ...range, side: 'end' })).toBe(300 + SPLITTER_KEY_STEP)
  })

  it('clamps and jumps with Home / End', () => {
    expect(keyResize('ArrowRight', true, { ...range, value: 390, side: 'start' })).toBe(400)
    expect(keyResize('Home', false, { ...range, side: 'start' })).toBe(200)
    expect(keyResize('End', false, { ...range, side: 'end' })).toBe(400)
  })

  it('ignores other keys', () => {
    expect(keyResize('a', false, { ...range, side: 'start' })).toBeNull()
  })
})

describe('Splitter', () => {
  it('is a focusable separator that resizes with the keyboard', async () => {
    const onresize = vi.fn()
    render(Splitter, { ...range, side: 'start', label: 'Resize sidebar', onresize })
    const splitter = screen.getByRole('separator', { name: 'Resize sidebar' })
    expect(splitter).toHaveAttribute('tabindex', '0')
    expect(splitter).toHaveAttribute('aria-valuenow', '300')
    await fireEvent.keyDown(splitter, { key: 'ArrowRight' })
    expect(onresize).toHaveBeenCalledWith(300 + SPLITTER_KEY_STEP)
  })

  it('double-click resets', async () => {
    const onreset = vi.fn()
    render(Splitter, { ...range, side: 'start', label: 'Resize', onresize: vi.fn(), onreset })
    await fireEvent.dblClick(screen.getByRole('separator'))
    expect(onreset).toHaveBeenCalledOnce()
  })
})
