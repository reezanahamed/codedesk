import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { $, browser, expect } from '@wdio/globals'
import { activeTab, closeAllTabs, press } from '../support/app.ts'
import { configFile } from '../support/sandbox.ts'

const SETTINGS = configFile('settings.json')
/** Where a broken file is kept when the app saves again (decision #202). */
const CORRUPT = configFile('settings.json.corrupt')
/** A file that isn't JSON. */
const BROKEN = '{ broken'
const fontSize = () => $('[role="spinbutton"][aria-label="Font size"]')
const pasteWarning = () => $('[role="switch"][aria-label="Warn before pasting many lines"]')

/** A value of `settings.json` as the app saved it. */
function saved(group: string, key: string): unknown {
  const file = JSON.parse(readFileSync(SETTINGS, 'utf8')) as Record<string, Record<string, unknown>>
  return file[group]?.[key]
}

describe('settings', () => {
  let before = ''

  beforeEach(async () => {
    before = readFileSync(SETTINGS, 'utf8')
    await closeAllTabs()
    await press('Ctrl+,')
    await expect(activeTab()).toHaveText('settings', { containing: true })
  })

  // Later test files expect the seeded settings.
  afterEach(() => writeFileSync(SETTINGS, before))

  it('saves a changed setting', async () => {
    const size = Number(await fontSize().getAttribute('aria-valuenow'))
    await fontSize().parentElement().$('button[aria-label="Bigger"]').click()
    await expect(fontSize()).toHaveAttribute('aria-valuenow', String(size + 1))
    await browser.waitUntil(() => saved('terminal', 'fontSize') === size + 1, {
      timeoutMsg: 'the font size was not saved',
    })

    const warns = (await pasteWarning().getAttribute('aria-checked')) === 'true'
    await pasteWarning().click()
    await expect(pasteWarning()).toHaveAttribute('aria-checked', String(!warns))
    await browser.waitUntil(() => saved('terminal', 'pasteWarning') === !warns, {
      timeoutMsg: 'the paste warning was not saved',
    })
  })

  it('follows a hand edit of the settings file', async () => {
    const file = JSON.parse(before) as { terminal?: Record<string, unknown> }
    const size = Number(await fontSize().getAttribute('aria-valuenow')) + 2
    writeFileSync(
      SETTINGS,
      JSON.stringify({ ...file, terminal: { ...file.terminal, fontSize: size } }),
    )
    await expect(fontSize()).toHaveAttribute('aria-valuenow', String(size))
  })

  it('keeps the settings when the file is broken, and the file on the next change', async () => {
    const size = Number(await fontSize().getAttribute('aria-valuenow'))
    writeFileSync(SETTINGS, BROKEN)
    await expect($('.toast*=Problem in the settings file')).toBeDisplayed()
    await expect(fontSize()).toHaveAttribute('aria-valuenow', String(size))

    await fontSize().parentElement().$('button[aria-label="Bigger"]').click()
    await browser.waitUntil(
      () => existsSync(CORRUPT) && saved('terminal', 'fontSize') === size + 1,
      {
        timeoutMsg: 'the broken file was not kept, or the change not saved',
      },
    )
    expect(readFileSync(CORRUPT, 'utf8')).toBe(BROKEN)
  })
})
