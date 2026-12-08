import { getCurrentWindow } from '@tauri-apps/api/window'
import { guard } from './invoke'

/**
 * Window controls for the custom title bar. Dragging uses the
 * `data-tauri-drag-region` attribute (Tauri handles it, incl. double-click to
 * maximize). Permissions: src-tauri/capabilities/default.json.
 */

export function minimizeWindow(): Promise<void> {
  return guard(() => getCurrentWindow().minimize())
}

export function toggleMaximizeWindow(): Promise<void> {
  return guard(() => getCurrentWindow().toggleMaximize())
}

export function isWindowMaximized(): Promise<boolean> {
  return guard(() => getCurrentWindow().isMaximized())
}

export function closeWindow(): Promise<void> {
  return guard(() => getCurrentWindow().close())
}

/** Closes the window for sure (after the user agreed): no close-requested event. */
export function destroyWindow(): Promise<void> {
  return guard(() => getCurrentWindow().destroy())
}

/**
 * Every way of closing the window (✕, `Ctrl+Shift+Q`, the window manager) comes
 * here first. `keepOpen` answers at once: `true` keeps the window open (the app
 * asks the user instead). Returns the function that stops listening.
 */
export function onWindowCloseRequested(keepOpen: () => boolean): Promise<() => void> {
  return guard(() =>
    getCurrentWindow().onCloseRequested((event) => {
      if (keepOpen()) event.preventDefault()
    }),
  )
}
