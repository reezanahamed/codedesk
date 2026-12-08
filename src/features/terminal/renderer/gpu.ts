import type { RenderBackend } from './types'

/** The parts of xterm's `WebglAddon` this module needs (so tests can fake it). */
export interface GpuAddon {
  onContextLoss(listener: () => void): { dispose(): void }
  dispose(): void
}

export interface GpuRendererOptions<A extends GpuAddon> {
  /** Create the WebGL addon (may throw when WebGL2 is missing). */
  create: () => A
  /** Load it into the terminal (may throw when the context can't be made). */
  load: (addon: A) => void
  /** Called when we drop to the DOM renderer later (context lost). */
  onFallback: (reason: string) => void
}

/**
 * Try the WebGL renderer; fall back to the DOM renderer if it can't start or
 * if its context is lost later (WebKitGTK drops contexts on suspend, driver
 * resets, or memory pressure — tauri docs "Linux graphics issues").
 * After a loss we stay on DOM: losses tend to repeat on the same machine.
 */
export function startGpuRenderer<A extends GpuAddon>(
  options: GpuRendererOptions<A>,
): {
  backend: RenderBackend
  dispose: () => void
} {
  let addon: A
  try {
    addon = options.create()
    options.load(addon)
  } catch (error) {
    console.warn('WebGL terminal renderer unavailable, using DOM renderer', error)
    return { backend: 'dom', dispose: () => {} }
  }
  let disposed = false
  const dispose = () => {
    if (disposed) return
    disposed = true
    lossListener.dispose()
    addon.dispose()
  }
  const lossListener = addon.onContextLoss(() => {
    dispose()
    options.onFallback('WebGL context lost')
  })
  return { backend: 'webgl', dispose }
}
