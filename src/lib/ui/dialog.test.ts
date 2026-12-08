import { fireEvent, render, screen } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { expect, it } from 'vitest'
import Dialog from './Dialog.svelte'

const html = (markup: string) => createRawSnippet(() => ({ render: () => markup }))

it('Tab stays inside the dialog when its last button is disabled', async () => {
  render(Dialog, {
    props: {
      title: 'Edit',
      oncancel: () => {},
      children: html('<input aria-label="Name" />'),
      actions: html('<div><button>Cancel</button><button disabled>Save</button></div>'),
    },
  })
  const cancel = screen.getByRole('button', { name: 'Cancel' })
  cancel.focus()
  await fireEvent.keyDown(cancel, { key: 'Tab' })
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Name' }))
})
