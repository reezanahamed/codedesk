/**
 * A fake release server for the update test (13.8): `latest.json` offers version
 * 99.0.0, whose file is signed by a throwaway key made for this run (never the
 * real key). The E2E build reads its address and public key from the variables
 * in `env` (`src-tauri/src/commands/update.rs`). Made once by the launcher.
 */
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { freePort } from './sshd.ts'

/** The version `latest.json` offers. */
export const TEST_UPDATE_VERSION = '99.0.0'
/** The launcher's server, found by the workers through this variable. */
const ENV_VARIABLE = 'CODEDESK_E2E_UPDATE_ENV'
const LOCALHOST = '127.0.0.1'
const FILE = 'update.bin'
const LATEST = 'latest.json'
/** What the E2E build looks in (`linux-x86_64-{bundle}` first; it has no bundle). */
const PLATFORM = 'linux-x86_64'

export interface UpdateServer {
  /** Variables for the app. */
  env: Record<string, string>
  stop: () => void
}

/** `tauri signer`, with an empty password (`--ci`: no questions). */
function signer(args: string[]): void {
  execFileSync('pnpm', ['exec', 'tauri', 'signer', ...args], { stdio: 'ignore' })
}

export function updateServer(): UpdateServer {
  const known = process.env[ENV_VARIABLE]
  if (known) return { env: JSON.parse(known) as Record<string, string>, stop: () => {} }
  const dir = mkdtempSync(join(tmpdir(), 'codedesk-update-'))
  const key = join(dir, 'test.key')
  signer(['generate', '--ci', '-w', key])
  writeFileSync(join(dir, FILE), 'not a real update')
  signer(['sign', '-f', key, '-p', '', join(dir, FILE)])
  const port = freePort()
  const latest = {
    version: TEST_UPDATE_VERSION,
    notes: 'Test release',
    pub_date: new Date().toISOString(),
    platforms: {
      [PLATFORM]: {
        url: `http://${LOCALHOST}:${port}/${FILE}`,
        signature: readFileSync(join(dir, `${FILE}.sig`), 'utf8'),
      },
    },
  }
  writeFileSync(join(dir, LATEST), JSON.stringify(latest))
  const server: Server = createServer((request, response) => {
    const name = request.url === `/${LATEST}` ? LATEST : request.url === `/${FILE}` ? FILE : null
    if (!name) return void response.writeHead(404).end()
    response.writeHead(200).end(readFileSync(join(dir, name)))
  }).listen(port, LOCALHOST)
  const env = {
    CODEDESK_TEST_UPDATE_ENDPOINT: `http://${LOCALHOST}:${port}/${LATEST}`,
    CODEDESK_TEST_UPDATE_PUBKEY: readFileSync(`${key}.pub`, 'utf8').trim(),
  }
  process.env[ENV_VARIABLE] = JSON.stringify(env)
  return {
    env,
    stop: () => {
      server.close()
      rmSync(dir, { recursive: true, force: true })
    },
  }
}
