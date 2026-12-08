import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import { copyText } from '../../lib/ipc/clipboard'
import { toasts } from '../../lib/stores/toasts.svelte'
import ToastHost from './ToastHost.svelte'

vi.mock('../../lib/ipc/clipboard', () => ({ copyText: vi.fn(), pasteText: vi.fn() }))

beforeEach(() => {
  vi.clearAllMocks()
  for (const toast of [...toasts.items]) toasts.dismiss(toast.id)
})

it('Copy details uses the app clipboard and says when it fails', async () => {
  vi.mocked(copyText).mockRejectedValueOnce({ code: 'clipboard', message: 'refused' })
  toasts.error("Couldn't save", { code: 'config_io', message: 'disk full' })
  render(ToastHost)
  await fireEvent.click(screen.getByRole('button', { name: 'Copy details' }))
  expect(copyText).toHaveBeenCalledWith(expect.stringContaining('disk full'))
  await vi.waitFor(() => expect(screen.getByText("Couldn't copy the details")).toBeTruthy())
})
