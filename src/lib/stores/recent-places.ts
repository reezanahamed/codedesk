import { folders } from './folders.svelte'
import { serverFolders, type RecentPlace } from './server-folders.svelte'
import { tabActions } from './tab-actions.svelte'

/** `~/projects/shop` here, `prod:/var/www/shop` on a server. */
export function recentPlaceText(place: RecentPlace): string {
  return place.kind === 'local' ? folders.display(place.path) : `${place.host.name}:${place.path}`
}

/** A new tab in a recent folder (on a server: connect first if needed). */
export function openRecentPlace(place: RecentPlace): Promise<void> {
  return place.kind === 'local'
    ? tabActions.open(place.path)
    : serverFolders.openRecent(place.host, place.path)
}

/** Key for lists. */
export function recentPlaceKey(place: RecentPlace): string {
  return place.kind === 'local' ? `local:${place.path}` : `${place.host.id}:${place.path}`
}
