/** `pnpm screenshots`: the README pictures (`screenshots/readme.e2e.ts`). */
import { config as base } from './wdio.conf.ts'

export const config: WebdriverIO.Config = { ...base, specs: ['./screenshots/**/*.e2e.ts'] }
