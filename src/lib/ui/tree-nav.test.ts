import { describe, expect, it } from 'vitest'
import { findByPrefix, parentIndex, treeKeyAction, type TreeNavItem } from './tree-nav'
import { scrollTopFor, visibleRange } from './virtual-range'

const item = (label: string, depth: number, expandable = false, expanded = false): TreeNavItem => ({
  label,
  depth,
  expandable,
  expanded,
})

// src/ (open) > auth/ (closed), main.ts ; README.md
const ITEMS = [
  item('src', 0, true, true),
  item('auth', 1, true),
  item('main.ts', 1),
  item('README.md', 0),
]

describe('treeKeyAction', () => {
  it('moves with arrows, Home/End and pages, clamped', () => {
    expect(treeKeyAction(ITEMS, 0, 'ArrowDown', 10)).toEqual({ type: 'select', index: 1 })
    expect(treeKeyAction(ITEMS, 0, 'ArrowUp', 10)).toEqual({ type: 'select', index: 0 })
    expect(treeKeyAction(ITEMS, 3, 'ArrowDown', 10)).toEqual({ type: 'select', index: 3 })
    expect(treeKeyAction(ITEMS, 2, 'Home', 10)).toEqual({ type: 'select', index: 0 })
    expect(treeKeyAction(ITEMS, 0, 'End', 10)).toEqual({ type: 'select', index: 3 })
    expect(treeKeyAction(ITEMS, 0, 'PageDown', 2)).toEqual({ type: 'select', index: 2 })
    expect(treeKeyAction(ITEMS, 3, 'PageUp', 2)).toEqual({ type: 'select', index: 1 })
  })

  it('→ expands a closed folder, then goes to its first child', () => {
    expect(treeKeyAction(ITEMS, 1, 'ArrowRight', 10)).toEqual({ type: 'toggle', index: 1 })
    expect(treeKeyAction(ITEMS, 0, 'ArrowRight', 10)).toEqual({ type: 'select', index: 1 })
    expect(treeKeyAction(ITEMS, 2, 'ArrowRight', 10)).toBeNull()
  })

  it('← collapses an open folder, else goes to the parent', () => {
    expect(treeKeyAction(ITEMS, 0, 'ArrowLeft', 10)).toEqual({ type: 'toggle', index: 0 })
    expect(treeKeyAction(ITEMS, 2, 'ArrowLeft', 10)).toEqual({ type: 'select', index: 0 })
    expect(treeKeyAction(ITEMS, 3, 'ArrowLeft', 10)).toBeNull()
  })

  it('Enter activates; nothing selected → arrows pick an end', () => {
    expect(treeKeyAction(ITEMS, 2, 'Enter', 10)).toEqual({ type: 'activate', index: 2 })
    expect(treeKeyAction(ITEMS, -1, 'ArrowDown', 10)).toEqual({ type: 'select', index: 0 })
    expect(treeKeyAction(ITEMS, -1, 'ArrowUp', 10)).toEqual({ type: 'select', index: 3 })
    expect(treeKeyAction(ITEMS, -1, 'Enter', 10)).toBeNull()
    expect(treeKeyAction([], 0, 'ArrowDown', 10)).toBeNull()
    expect(treeKeyAction(ITEMS, 0, 'x', 10)).toBeNull()
  })

  it('parentIndex finds the nearest shallower row', () => {
    expect(parentIndex(ITEMS, 2)).toBe(0)
    expect(parentIndex(ITEMS, 0)).toBe(-1)
  })
})

describe('findByPrefix', () => {
  it('one letter cycles from the next row, longer text may stay', () => {
    const items = [item('alpha', 0), item('beta', 0), item('Apple', 0)]
    expect(findByPrefix(items, 0, 'a')).toBe(2)
    expect(findByPrefix(items, 2, 'a')).toBe(0)
    expect(findByPrefix(items, 0, 'al')).toBe(0)
    expect(findByPrefix(items, 0, 'APP')).toBe(2)
    expect(findByPrefix(items, 0, 'z')).toBe(-1)
  })
})

describe('virtual range', () => {
  it('draws the visible rows plus overscan', () => {
    expect(visibleRange(10_000, 24, 0, 240, 8)).toEqual({ start: 0, end: 18 })
    expect(visibleRange(10_000, 24, 2400, 240, 8)).toEqual({ start: 92, end: 118 })
    expect(visibleRange(5, 24, 0, 240, 8)).toEqual({ start: 0, end: 5 })
    expect(visibleRange(0, 24, 0, 240, 8)).toEqual({ start: 0, end: 0 })
  })

  it('scrolls only as far as needed to show a row', () => {
    expect(scrollTopFor(5, 24, 0, 240)).toBe(0)
    expect(scrollTopFor(20, 24, 0, 240)).toBe(21 * 24 - 240)
    expect(scrollTopFor(2, 24, 240, 240)).toBe(48)
  })
})
