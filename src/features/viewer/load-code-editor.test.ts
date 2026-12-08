import { describe, expect, it } from 'vitest'
import { warmUpCodeEditor } from './load-code-editor'

describe('warmUpCodeEditor', () => {
  it('draws a hidden view once and leaves nothing behind', async () => {
    const before = document.body.childElementCount
    await warmUpCodeEditor()
    expect(document.body.childElementCount).toBe(before)
    expect(document.querySelector('.cm-editor')).toBeNull()
  })
})
