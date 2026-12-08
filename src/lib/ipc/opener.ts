import { openUrl } from '@tauri-apps/plugin-opener'
import { guard } from './invoke'

/**
 * Open a web link in the system browser. Only http(s) is allowed — by this check
 * and by the capability scope in src-tauri/capabilities/default.json.
 */
export function openExternalUrl(url: string): Promise<void> {
  return guard(async () => {
    if (!isWebUrl(url)) throw new Error(`Not a web link: ${url}`)
    await openUrl(url)
  })
}

/** `true` for http:// and https:// URLs. */
export function isWebUrl(url: string): boolean {
  try {
    const { protocol } = new URL(url)
    return protocol === 'https:' || protocol === 'http:'
  } catch {
    return false
  }
}
