/**
 * The update test (13.8) in an app of its own: only this app checks a fake
 * release server (`support/update-server.ts`), so no other test sees the popup.
 * `pnpm e2e` runs it after `wdio.conf.ts`.
 */
import type { TauriServiceOptions } from '@wdio/tauri-service'
import { removeSandbox, sandbox } from './support/sandbox.ts'
import { updateServer } from './support/update-server.ts'
import { config as base } from './wdio.conf.ts'

const server = updateServer()
const service: TauriServiceOptions = {
  driverProvider: 'embedded',
  env: { ...sandbox().env, ...server.env },
}

export const config: WebdriverIO.Config = {
  ...base,
  specs: ['./update/**/*.e2e.ts'],
  services: [['@wdio/tauri-service', service]],
  onComplete: () => {
    server.stop()
    removeSandbox()
  },
}
