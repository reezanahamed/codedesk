import { open } from '@tauri-apps/plugin-dialog'
import { guard } from './invoke'

/** The system file picker. Resolves to the chosen absolute path, or null on cancel. */
export function pickFile(title: string, startIn?: string): Promise<string | null> {
  return guard(() => open({ directory: false, multiple: false, title, defaultPath: startIn }))
}

/**
 * The system folder picker. Resolves to the chosen absolute path, or null when
 * the user cancels. `startIn` is the folder it opens at (default: the OS choice).
 */
export function pickFolder(title: string, startIn?: string): Promise<string | null> {
  return guard(() => open({ directory: true, multiple: false, title, defaultPath: startIn }))
}
