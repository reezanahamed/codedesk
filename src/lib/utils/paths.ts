/** Helpers for showing folder paths (UI only; Rust validates real paths). */

/** Shown for the home folder and for tabs without a folder. */
export const HOME_SYMBOL = '~'

/** `/home/me/projects/shop` → `~/projects/shop` (when `home` is `/home/me`). */
export function displayPath(path: string, home: string | null): string {
  if (!home) return path
  const base = home.endsWith('/') ? home.slice(0, -1) : home
  if (path === base) return HOME_SYMBOL
  if (path.startsWith(`${base}/`)) return `${HOME_SYMBOL}${path.slice(base.length)}`
  return path
}

/** `~/projects/shop` → `/home/me/projects/shop` (the opposite of `displayPath`). */
export function expandHome(path: string, home: string | null): string {
  return home && path.startsWith(`${HOME_SYMBOL}/`) ? joinPath(home, path.slice(2)) : path
}

/** Last part of a path for labels: `~/projects/shop` → `shop`, null or `~` → `~`. */
export function folderName(path: string | null): string {
  if (path === null) return HOME_SYMBOL
  // Only `/`: a `:` belongs to the name (`backup:2026`).
  const parts = path.split('/').filter(Boolean)
  return parts.at(-1) ?? path
}

/**
 * Relative paths inside an opened folder are `/`-separated, `''` = the folder
 * itself (same format as Rust's `core_fs::relative_text`).
 */

/** `('src', 'a.ts')` → `src/a.ts`; `('', 'src')` → `src`. */
export function childPath(dir: string, name: string): string {
  return dir === '' ? name : `${dir}/${name}`
}

/** `src/auth/a.ts` → `src/auth`; `a.ts` → `''`. */
export function parentPath(rel: string): string {
  const cut = rel.lastIndexOf('/')
  return cut < 0 ? '' : rel.slice(0, cut)
}

/** Absolute path of `rel` inside `root` (Linux; Windows paths come in v2). */
export function joinPath(root: string, rel: string): string {
  if (rel === '') return root
  return root.endsWith('/') ? `${root}${rel}` : `${root}/${rel}`
}
