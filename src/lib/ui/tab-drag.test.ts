import { describe, expect, it } from 'vitest'
import { dropIndex } from './tab-drag'

describe('dropIndex', () => {
  const centers = [50, 150, 250] // three tabs, 100px wide

  it('counts the other tabs left of the pointer', () => {
    expect(dropIndex(40, centers, 0)).toBe(0) // no move
    expect(dropIndex(160, centers, 0)).toBe(1) // past the 2nd tab's middle
    expect(dropIndex(400, centers, 0)).toBe(2) // to the end
    expect(dropIndex(10, centers, 2)).toBe(0) // last tab to the front
    expect(dropIndex(140, centers, 2)).toBe(1)
  })
})
