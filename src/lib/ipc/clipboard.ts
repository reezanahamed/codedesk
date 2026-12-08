import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager'
import { guard } from './invoke'

/**
 * System clipboard (text only). Uses the Tauri plugin, because the web clipboard
 * API is unreliable in WebKitGTK (reading needs a permission prompt).
 */
export function copyText(text: string): Promise<void> {
  return guard(() => writeText(text))
}

/** Clipboard text, or '' when the clipboard holds no text. */
export function pasteText(): Promise<string> {
  return guard(() => readText())
}
