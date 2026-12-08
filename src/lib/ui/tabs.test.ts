import { fireEvent, render, screen } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { describe, expect, it, vi } from 'vitest'
import Tabs from './Tabs.svelte'

const items = [
  { id: 'a', label: 'claude · shop', dot: 'accent' as const, dotLabel: 'working' },
  { id: 'b', label: 'codex · shop' },
]

describe('Tabs', () => {
  it('marks the active tab and selects on click', async () => {
    const onselect = vi.fn()
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect })
    expect(screen.getByRole('tab', { name: /claude · shop/ })).toHaveAttribute(
      'aria-selected',
      'true',
    )
    await fireEvent.click(screen.getByRole('tab', { name: /codex · shop/ }))
    expect(onselect).toHaveBeenCalledWith('b')
  })

  it('arrow keys move to the next tab (wrapping)', async () => {
    const onselect = vi.fn()
    render(Tabs, { items, activeId: 'b', label: 'Tabs', onselect })
    await fireEvent.keyDown(screen.getByRole('tab', { name: /codex/ }), { key: 'ArrowRight' })
    expect(onselect).toHaveBeenCalledWith('a')
  })

  it('close button and middle click close a tab', async () => {
    const onclose = vi.fn()
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn(), onclose })
    await fireEvent.click(screen.getByRole('button', { name: 'Close tab codex · shop' }))
    expect(onclose).toHaveBeenCalledWith('b')
    await fireEvent(
      screen.getByRole('tab', { name: /claude/ }),
      new MouseEvent('auxclick', { button: 1, bubbles: true }),
    )
    expect(onclose).toHaveBeenCalledWith('a')
  })

  it('states the dot meaning in words', () => {
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn() })
    expect(screen.getByText('working')).toHaveClass('visually-hidden')
  })

  // Regression: with many tabs the row overflowed into the viewer. The list must
  // scroll on its own and the `after` content (+ button) must sit outside it.
  it('renders `after` outside the scrolling tab list', () => {
    const after = createRawSnippet(() => ({
      render: () => '<button aria-label="New tab">+</button>',
    }))
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn(), after })
    const list = screen.getByRole('tablist')
    expect(list).not.toContainElement(screen.getByRole('button', { name: 'New tab' }))
  })

  it('turns a vertical wheel into sideways scrolling', async () => {
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn() })
    const list = screen.getByRole('tablist')
    await fireEvent.wheel(list, { deltaY: 40 })
    expect(list.scrollLeft).toBe(40)
  })

  it('dragging a tab past its neighbour reorders; a small move is just a click', async () => {
    const onreorder = vi.fn()
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn(), onreorder })
    const tabEls = screen.getAllByRole('tab')
    tabEls.forEach((el, i) => {
      el.getBoundingClientRect = () => ({ left: i * 100, width: 100 }) as DOMRect
    })
    await fireEvent.pointerDown(tabEls[0]!, { button: 0, clientX: 10 })
    await fireEvent.pointerMove(window, { clientX: 12 }) // below the threshold
    expect(onreorder).not.toHaveBeenCalled()
    await fireEvent.pointerMove(window, { clientX: 160 }) // past b's middle
    expect(onreorder).toHaveBeenCalledWith('a', 1)
    await fireEvent.pointerUp(window)
    await fireEvent.pointerMove(window, { clientX: 10 })
    expect(onreorder).toHaveBeenCalledTimes(1)
  })

  it('double-click renames; Escape cancels', async () => {
    const onrename = vi.fn()
    render(Tabs, { items, activeId: 'a', label: 'Tabs', onselect: vi.fn(), onrename })
    await fireEvent.dblClick(screen.getByRole('tab', { name: /codex/ }))
    const input = screen.getByRole('textbox', { name: 'Rename tab codex · shop' })
    await fireEvent.keyDown(input, { key: 'Escape' })
    expect(onrename).not.toHaveBeenCalled()
    await fireEvent.dblClick(screen.getByRole('tab', { name: /codex/ }))
    const again = screen.getByRole('textbox', { name: 'Rename tab codex · shop' })
    await fireEvent.input(again, { target: { value: 'tests' } })
    await fireEvent.blur(again)
    expect(onrename).toHaveBeenCalledWith('b', 'tests')
  })
})
