/**
 * Where a dragged tab lands: its new index is the number of *other* tabs whose
 * middle is left of the pointer. `centers` are the tabs' middle x positions in
 * their current order; `from` is the dragged tab's current index.
 */
export function dropIndex(pointerX: number, centers: number[], from: number): number {
  return centers.filter((center, index) => index !== from && center < pointerX).length
}
