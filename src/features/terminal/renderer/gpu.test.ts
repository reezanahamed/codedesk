import { describe, expect, it, vi } from 'vitest'
import { startGpuRenderer, type GpuAddon } from './gpu'

class FakeWebgl implements GpuAddon {
  lossListener: (() => void) | null = null
  disposed = false
  onContextLoss(listener: () => void) {
    this.lossListener = listener
    return { dispose: () => (this.lossListener = null) }
  }
  dispose() {
    this.disposed = true
  }
}

describe('startGpuRenderer (WebGL → DOM fallback)', () => {
  it('uses WebGL when it starts', () => {
    const addon = new FakeWebgl()
    const load = vi.fn()
    const result = startGpuRenderer({ create: () => addon, load, onFallback: vi.fn() })
    expect(result.backend).toBe('webgl')
    expect(load).toHaveBeenCalledWith(addon)
  })

  it('falls back to DOM when WebGL2 is missing (create throws)', () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    const result = startGpuRenderer({
      create: () => {
        throw new Error('WebGL2 not supported')
      },
      load: vi.fn(),
      onFallback: vi.fn(),
    })
    expect(result.backend).toBe('dom')
  })

  it('falls back to DOM when loading fails (no context)', () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    const result = startGpuRenderer({
      create: () => new FakeWebgl(),
      load: () => {
        throw new Error('could not create context')
      },
      onFallback: vi.fn(),
    })
    expect(result.backend).toBe('dom')
  })

  it('drops to DOM for good after a context loss', () => {
    const addon = new FakeWebgl()
    const onFallback = vi.fn()
    startGpuRenderer({ create: () => addon, load: vi.fn(), onFallback })
    addon.lossListener?.()
    expect(addon.disposed).toBe(true)
    expect(onFallback).toHaveBeenCalledOnce()
    expect(addon.lossListener).toBeNull()
  })

  it('dispose is safe to call twice', () => {
    const addon = new FakeWebgl()
    const result = startGpuRenderer({ create: () => addon, load: vi.fn(), onFallback: vi.fn() })
    result.dispose()
    result.dispose()
    expect(addon.disposed).toBe(true)
  })
})
