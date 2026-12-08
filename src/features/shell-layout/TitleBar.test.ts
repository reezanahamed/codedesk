import { fireEvent, render, screen } from '@testing-library/svelte'
import { expect, it, vi } from 'vitest'
import TitleBar from './TitleBar.svelte'

vi.mock('../../lib/ipc/window', () => ({
  closeWindow: vi.fn(),
  isWindowMaximized: vi.fn(() => Promise.resolve(false)),
  minimizeWindow: vi.fn(),
  toggleMaximizeWindow: vi.fn(),
}))

it('the logo opens the welcome screen; the folder name is only a label (13.4b)', async () => {
  const onhomeclick = vi.fn()
  render(TitleBar, { folder: 'DrGrand', onhomeclick })
  await fireEvent.click(screen.getByRole('button', { name: 'CodeDesk: welcome screen' }))
  expect(onhomeclick).toHaveBeenCalledOnce()
  expect(screen.getByText('DrGrand').closest('button')).toBeNull()
})
