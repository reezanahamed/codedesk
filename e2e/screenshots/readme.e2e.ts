/**
 * The README screenshots (`pnpm screenshots` → `assets/screenshots/`), from the
 * real app in the sandbox: a small demo project, a plain prompt (no user or host
 * name), one fake agent at work in a second tab.
 */
import { copyFileSync, mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { $, browser } from '@wdio/globals'
import { openRecent, press, runInTerminal, treeItem, waitForPrompt } from '../support/app.ts'
import { PROJECT_NAME, sandbox } from '../support/sandbox.ts'

const OUT = fileURLToPath(new URL('../../assets/screenshots/', import.meta.url))
/** The tests' fake agent (`support/fake-claude.sh`). */
const FAKE_AGENT = fileURLToPath(new URL('../support/fake-claude.sh', import.meta.url))
/** Logical window size; the PNG is twice that on a HiDPI screen. */
const WINDOW = { width: 1440, height: 900 }
/** Fonts, syntax colors and the agent dot need a moment to settle. */
const SETTLE_MS = 1500

const MAIN_RS = `use std::env;

/// Greets everyone named on the command line.
fn main() {
    let names: Vec<String> = env::args().skip(1).collect();
    if names.is_empty() {
        println!("Hello, world!");
        return;
    }
    for name in &names {
        println!("Hello, {name}!");
    }
}
`
const CARGO_TOML = `[package]
name = "hello"
version = "0.1.0"
edition = "2024"
`

async function shot(name: string): Promise<void> {
  await browser.pause(SETTLE_MS)
  await browser.saveScreenshot(join(OUT, `${name}.png`))
}

/**
 * A copy of `sh` named `claude`: running the fake agent with it, the tab shows
 * the program name `claude` (the script alone runs as `sh`).
 */
function agentProgram(): string {
  const program = join(mkdtempSync(join(tmpdir(), 'codedesk-shots-')), 'claude')
  copyFileSync(realpathSync('/bin/sh'), program)
  return program
}

describe('README screenshots', () => {
  before(() => {
    mkdirSync(OUT, { recursive: true })
    const project = sandbox().project
    writeFileSync(join(project, 'main.rs'), MAIN_RS)
    writeFileSync(join(project, 'Cargo.toml'), CARGO_TOML)
  })

  it('takes them', async () => {
    await browser.setWindowSize(WINDOW.width, WINDOW.height)
    await shot('welcome')

    await openRecent(PROJECT_NAME)
    await waitForPrompt()
    await press('Ctrl+Shift+T')
    await waitForPrompt()
    await runInTerminal(`${agentProgram()} ${FAKE_AGENT}`)
    await runInTerminal('add a --shout flag')
    await press('Alt+1')
    await runInTerminal("PS1='\\w $ '; clear")
    await waitForPrompt()
    await runInTerminal('ls')
    await runInTerminal('cat Cargo.toml')
    await treeItem('main.rs').click()
    await $('section[aria-label="Viewer"]').waitForDisplayed()
    await shot('main')

    await $('button[aria-label="Close popup"]').click()
    await press('Ctrl+,')
    await shot('settings')
  })
})
