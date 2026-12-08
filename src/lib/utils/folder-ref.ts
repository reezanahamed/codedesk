import type { FolderRef } from '../ipc/types'

/**
 * One string per open folder, for maps: the same path on this computer and on a
 * server (or on two servers) are different folders.
 */
export function folderKey(folder: FolderRef): string {
  const { location, root } = folder
  return location.kind === 'local' ? `local:${root}` : `remote:${location.connectionId}:${root}`
}

/** On this computer: the system's file manager and apps can open its files. */
export function isLocal(folder: FolderRef): boolean {
  return folder.location.kind === 'local'
}
