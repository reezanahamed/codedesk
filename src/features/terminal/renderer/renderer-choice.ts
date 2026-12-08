import type { RenderBackend } from './types'

/**
 * `VITE_TERMINAL_RENDERER` (testing WebGL vs DOM on a given machine) wins over
 * the GPU setting; anything else there means "follow the setting".
 */
export function rendererOverride(value: string | undefined): RenderBackend | undefined {
  return value === 'webgl' || value === 'dom' ? value : undefined
}

/**
 * Which drawing method to try: the override, else the GPU setting. WebGL still
 * falls back to DOM by itself if it fails.
 */
export function preferredBackend(override: RenderBackend | undefined, gpu: boolean): RenderBackend {
  return override ?? (gpu ? 'webgl' : 'dom')
}

/** Plain words for each drawing method (shown in dev builds). */
export const BACKEND_LABELS: Record<RenderBackend, string> = {
  webgl: 'WebGL (graphics card)',
  dom: 'DOM (no graphics card)',
}

let lastAnnounced: RenderBackend | null = null

/**
 * True when `backend` differs from the last one announced. With many tabs each
 * renderer reports its backend; only a change is worth a message.
 */
export function shouldAnnounceBackend(backend: RenderBackend): boolean {
  if (backend === lastAnnounced) return false
  lastAnnounced = backend
  return true
}
