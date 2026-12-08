import { fireEvent, render, screen } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { describe, expect, it, vi } from 'vitest'
import TreeView, { type TreeItem } from './TreeView.svelte'

const ROW_HEIGHT = 24
const items: TreeItem[] = [
  { key: 'src', label: 'src', depth: 0, expandable: true, expanded: true },
  { key: 'src/auth', label: 'auth', depth: 1, expandable: true, expanded: false },
  { key: 'src/main.ts', label: 'main.ts', depth: 1, expandable: false, expanded: false },
  { key: 'README.md', label: 'README.md', depth: 0, expandable: false, expanded: false },
]

const content = createRawSnippet((item: () => TreeItem) => ({
  render: () => `<span>${item().label}</span>`,
}))

function setup(selectedKey: string | null = 'src', list: TreeItem[] = items) {
  const props = {
    items: list,
    selectedKey,
    label: 'Files',
    rowHeight: ROW_HEIGHT,
    content,
    onselect: vi.fn(),
    ontoggle: vi.fn(),
    onactivate: vi.fn(),
    oncontextmenu: vi.fn(),
  }
  render(TreeView, props)
  return { ...props, tree: screen.getByRole('tree', { name: 'Files' }) }
}

describe('TreeView', () => {
  it('renders rows with level, expanded state, guides and chevrons', () => {
    setup()
    const rows = screen.getAllByRole('treeitem')
    expect(rows).toHaveLength(4)
    expect(rows[0]).toHaveAttribute('aria-expanded', 'true')
    expect(rows[1]).toHaveAttribute('aria-expanded', 'false')
    expect(rows[1]).toHaveAttribute('aria-level', '2')
    expect(rows[2]).not.toHaveAttribute('aria-expanded')
    expect(rows[0]).toHaveAttribute('aria-selected', 'true')
    expect(rows[1]?.querySelectorAll('.guide')).toHaveLength(1)
    expect(rows[0]).toHaveTextContent('▾')
    expect(rows[1]).toHaveTextContent('▸')
  })

  it('click toggles folders and activates files', async () => {
    const { ontoggle, onactivate, onselect } = setup()
    await fireEvent.click(screen.getByText('auth'))
    expect(onselect).toHaveBeenLastCalledWith(items[1])
    expect(ontoggle).toHaveBeenCalledWith(items[1])
    await fireEvent.click(screen.getByText('main.ts'))
    expect(onactivate).toHaveBeenCalledWith(items[2])
  })

  it('keyboard: ↓ selects, → expands, ← collapses, Enter activates', async () => {
    const { tree, onselect, ontoggle, onactivate } = setup('src/auth')
    await fireEvent.keyDown(tree, { key: 'ArrowDown' })
    expect(onselect).toHaveBeenLastCalledWith(items[2])
    await fireEvent.keyDown(tree, { key: 'ArrowRight' })
    expect(ontoggle).toHaveBeenLastCalledWith(items[1])
    await fireEvent.keyDown(tree, { key: 'ArrowLeft' })
    expect(onselect).toHaveBeenLastCalledWith(items[0])
    await fireEvent.keyDown(tree, { key: 'Enter' })
    expect(ontoggle).toHaveBeenLastCalledWith(items[1])
    expect(onactivate).not.toHaveBeenCalled()
  })

  it('points aria-activedescendant at the selected row', () => {
    const { tree } = setup('src/main.ts')
    const selected = screen.getAllByRole('treeitem')[2]
    expect(tree.getAttribute('aria-activedescendant')).toBe(selected?.id)
  })

  it('type-to-find selects by name', async () => {
    const { tree, onselect } = setup('src')
    await fireEvent.keyDown(tree, { key: 'r' })
    expect(onselect).toHaveBeenLastCalledWith(items[3])
  })

  it('right-click and the context-menu key open the menu', async () => {
    const { tree, oncontextmenu, onselect } = setup('src/main.ts')
    await fireEvent.contextMenu(screen.getByText('README.md'), { clientX: 10, clientY: 20 })
    expect(onselect).toHaveBeenLastCalledWith(items[3])
    expect(oncontextmenu).toHaveBeenLastCalledWith(items[3], 10, 20)
    await fireEvent.keyDown(tree, { key: 'F10', shiftKey: true })
    expect(oncontextmenu).toHaveBeenLastCalledWith(items[2], expect.any(Number), expect.any(Number))
  })

  it('draws only a window of rows for a huge list', () => {
    const many: TreeItem[] = Array.from({ length: 10_000 }, (_, i) => ({
      key: `f${i}`,
      label: `f${i}`,
      depth: 0,
      expandable: false,
      expanded: false,
    }))
    setup(null, many)
    expect(screen.getAllByRole('treeitem').length).toBeLessThan(100)
  })
})
