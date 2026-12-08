import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { $, browser, expect } from '@wdio/globals'
import {
  ENTER,
  closeAllTabs,
  dialog,
  press,
  runInTerminal,
  showView,
  tabs,
  terminalText,
  treeItem,
  waitForHelper,
} from '../support/app.ts'
import { restartSshd, stopSshd } from '../support/sshd.ts'
import { PROJECT_FILES, SERVER_NAME, sandbox } from '../support/sandbox.ts'

/** A polling round of the server's file watch (2 s) and some room. */
const SERVER_WATCH_MS = 10_000
/** How long the connection is gone (seconds). */
const BREAK_S = 3
const MS_PER_S = 1000
/** The first reconnect tries (1 s, 3 s, 5 s, `SSH_RECONNECT_DELAYS`) and room. */
const RECONNECT_MS = 30_000

describe('ssh', () => {
  before(async function () {
    // Needs an sshd: `scripts/get-test-sshd.sh` (decision #231).
    if (!sandbox().server) this.skip()
    await closeAllTabs()
  })

  it('connects, trusts the server once and opens a terminal there', async () => {
    await $('button*=Connect to server').click()
    await $(`button[title="New terminal on ${SERVER_NAME}"]`).click()

    await expect(dialog(`First time connecting to ${SERVER_NAME}`)).toBeDisplayed()
    await $('button*=Trust & connect').click()
    await expect(dialog(`Keep your terminals alive on ${SERVER_NAME}?`)).toBeDisplayed()
    await $('button*=Not now').click()

    await expect(tabs()).toBeElementsArrayOfSize(1)
    const knownHosts = join(sandbox().home, '.ssh', 'known_hosts')
    await browser.waitUntil(() => existsSync(knownHosts))
    expect(readFileSync(knownHosts, 'utf8')).toContain(`[127.0.0.1]:${sandbox().server?.port}`)
  })

  it('opens a folder on the server with its files', async () => {
    const { project } = sandbox()
    await press('Ctrl+Shift+O')
    await expect(dialog(`Open folder on ${SERVER_NAME}`)).toBeDisplayed()
    const path = $('input[aria-label="Folder path"]')
    await path.setValue(project)
    await browser.keys(ENTER)

    await expect(tabs()).toBeElementsArrayOfSize(2)
    await showView('Files')
    for (const file of PROJECT_FILES) await expect(treeItem(file)).toBeDisplayed()

    // The server's shell, and the panel follows the folder (by polling).
    const made = join(project, 'made-on-server')
    await runInTerminal(`touch ${made}`)
    await browser.waitUntil(() => existsSync(made), { timeout: SERVER_WATCH_MS })
    await expect(treeItem('made-on-server')).toBeDisplayed({ wait: SERVER_WATCH_MS })
  })

  it('keeps a terminal running through a break once the helper is installed', async () => {
    const { home, server } = sandbox()
    if (!server) throw new Error('no test server')
    await showView('SSH hosts')
    await $(`button[aria-label="Actions for ${SERVER_NAME}"]`).click()
    await $('[role="menuitem"]*=Keep terminals running').click()
    await waitForHelper(home, SERVER_NAME)

    // A new terminal runs in the helper; it prints while the connection is gone.
    await press('Ctrl+Shift+T')
    await expect(tabs()).toBeElementsArrayOfSize(3)
    await runInTerminal(`sleep ${BREAK_S}; echo after-$((1+1))`)
    stopSshd(server.dir)
    await browser.pause(BREAK_S * MS_PER_S)
    restartSshd(server.dir)

    // The app reconnects by itself and shows what was printed meanwhile.
    await browser.waitUntil(async () => (await terminalText()).includes('after-2'), {
      timeout: RECONNECT_MS,
      timeoutMsg: 'the output from the break did not come back',
    })
  })
})
