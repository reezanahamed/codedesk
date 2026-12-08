import { HOME_SYMBOL } from './paths'

/**
 * Paths typed into the server folder picker (screen 19). Servers are Linux /
 * Unix: `/` separates, `~` is the user's home there (not here).
 */

/** An absolute path for what was typed: `~` and relative paths start at `home`. */
export function expandServerPath(typed: string, home: string): string {
  const text = typed.trim()
  if (text.startsWith('/')) return text
  const homeSlash = home.endsWith('/') ? home : `${home}/`
  if (text === HOME_SYMBOL) return homeSlash
  if (text.startsWith(`${HOME_SYMBOL}/`)) return homeSlash + text.slice(2)
  return homeSlash + text
}

/** `/var/ww` → folder `/var/`, start of a name `ww` (the list shows matches). */
export function splitTyped(path: string): { dir: string; start: string } {
  const cut = path.lastIndexOf('/')
  return { dir: path.slice(0, cut + 1), start: path.slice(cut + 1) }
}

/** The folder above `dir` (with a slash at the end); `/` stays `/`. */
export function parentDir(dir: string): string {
  const trimmed = dir.replace(/\/+$/, '')
  return splitTyped(trimmed).dir || '/'
}

/** `path` with a slash at the end: the field then lists what is in it. */
export function asDir(path: string): string {
  return path.endsWith('/') ? path : `${path}/`
}

/** `dir` + `name` + `/`, for typing on. */
export function childDir(dir: string, name: string): string {
  return `${asDir(dir)}${name}/`
}
