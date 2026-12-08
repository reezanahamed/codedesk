/**
 * End-to-end tests: the real app, driven through the WebDriver server inside the
 * test build (decision #230). Run with `pnpm e2e` (builds first).
 */
import { fileURLToPath } from 'node:url'
import type { TauriCapabilities, TauriServiceOptions } from '@wdio/tauri-service'
import { removeSandbox, sandbox } from './support/sandbox.ts'

/** The debug build with the `e2e` feature (`pnpm e2e:build`), in the workspace target. */
const APP = fileURLToPath(new URL('../target/debug/codedesk', import.meta.url))
/** Checks after every test (`e2e/support/root-hooks.ts`). */
const ROOT_HOOKS = fileURLToPath(new URL('./support/root-hooks.ts', import.meta.url))
/** One test may wait for the app; a whole test must not hang the run. */
const TEST_TIMEOUT_MS = 60_000

const { env } = sandbox()
const service: TauriServiceOptions = { driverProvider: 'embedded', env }
const app: TauriCapabilities = { browserName: 'tauri', 'tauri:options': { application: APP } }

export const config: WebdriverIO.Config = {
  runner: 'local',
  specs: ['./specs/**/*.e2e.ts'],
  // One app per run: tests share it, one after the other.
  maxInstances: 1,
  services: [['@wdio/tauri-service', service]],
  capabilities: [app],
  logLevel: 'warn',
  framework: 'mocha',
  mochaOpts: { ui: 'bdd', timeout: TEST_TIMEOUT_MS, require: [ROOT_HOOKS] },
  reporters: ['spec'],
  // The service looks for the focused window before every lookup through
  // `tauri-plugin-wdio`, which the app doesn't have (5 s wait each time). A window
  // chosen once turns that off; the app has one window.
  before: async () => {
    await browser.switchToWindow(await browser.getWindowHandle())
  },
  onComplete: removeSandbox,
}
