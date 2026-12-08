/**
 * A real OpenSSH server for the SSH tests (decision #231): started as the user on
 * 127.0.0.1 with keys of its own, the sandbox's home as HOME (so nothing reaches
 * the real home), stopped at the end of the run. Everything about it is in one
 * folder, so a test (another process) can stop and start it again.
 */
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

/** Where `scripts/get-test-sshd.sh` unpacks it. */
const UNPACKED = fileURLToPath(
  new URL('../../target/test-tools/sshd/usr/sbin/sshd', import.meta.url),
)
const SYSTEM = '/usr/sbin/sshd'
const CONFIG_FILE = 'sshd_config'
/** The running server's process id (it changes when it starts again). */
const PID_FILE = 'pid'

/** Set in CI so the SSH tests can't be skipped without anyone noticing. */
const REQUIRE_SSHD_ENV = 'CODEDESK_REQUIRE_SSHD'

/**
 * `ATERMINAL_TEST_SSHD`, the unpacked one, or the system's; `null`: none
 * (an error instead when `CODEDESK_REQUIRE_SSHD` is set).
 */
export function sshdProgram(): string | null {
  const named = process.env.ATERMINAL_TEST_SSHD
  const found = [named, UNPACKED, SYSTEM].find((path) => path && existsSync(path)) ?? null
  if (!found && process.env[REQUIRE_SSHD_ENV]) {
    throw new Error(`no sshd, but ${REQUIRE_SSHD_ENV} is set: install openssh-server`)
  }
  return found
}

/** A free port on 127.0.0.1 (asked synchronously from a short Node process). */
export function freePort(): number {
  const script =
    "const s = require('net').createServer().listen(0, '127.0.0.1', () => {" +
    ' console.log(s.address().port); s.close() })'
  return Number(execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' }).trim())
}

/** A new ed25519 key pair without a passphrase at `path` (+ `.pub`). */
export function newKey(path: string): void {
  execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-C', 'e2e', '-f', path])
}

/** The child processes of `pid` (`pgrep` exits with 1 when there are none). */
function children(pid: string): string[] {
  try {
    return execFileSync('pgrep', ['-P', pid], { encoding: 'utf8' }).split('\n').filter(Boolean)
  } catch {
    return []
  }
}

/** Runs the server of `dir` in the background. */
function run(dir: string): void {
  const program = sshdProgram()
  if (!program) throw new Error('no sshd')
  const child = spawn(program, ['-D', '-e', '-f', join(dir, CONFIG_FILE)], { stdio: 'ignore' })
  if (child.pid === undefined) throw new Error(`sshd did not start: ${program}`)
  writeFileSync(join(dir, PID_FILE), String(child.pid))
  // Also when this process ends without the last hook.
  process.on('exit', () => child.kill())
}

/**
 * Starts a server in `dir`: logins with `loginKey` (a public key file) only.
 * Returns its port, or `null` without an `sshd`.
 */
export function startSshd(dir: string, loginKey: string, home: string): number | null {
  if (!sshdProgram()) return null
  mkdirSync(dir, { recursive: true })
  const hostKey = join(dir, 'host_key')
  newKey(hostKey)
  const authorized = join(dir, 'authorized_keys')
  writeFileSync(authorized, readFileSync(loginKey))
  const port = freePort()
  const config = [
    `Port ${port}`,
    'ListenAddress 127.0.0.1',
    `HostKey ${hostKey}`,
    `AuthorizedKeysFile ${authorized}`,
    'PidFile none',
    'StrictModes no',
    'UsePAM no',
    'PasswordAuthentication no',
    'KbdInteractiveAuthentication no',
    'Subsystem sftp internal-sftp',
    `SetEnv HOME=${home}`,
  ]
  writeFileSync(join(dir, CONFIG_FILE), `${config.join('\n')}\n`)
  run(dir)
  return port
}

/**
 * Stops the server of `dir` and its connections at once, without a goodbye
 * (like a network that breaks). Connections are processes below the server's,
 * found before anything is killed.
 */
export function stopSshd(dir: string): void {
  const file = join(dir, PID_FILE)
  if (!existsSync(file)) return
  const pid = readFileSync(file, 'utf8').trim()
  const connections = children(pid)
  const loggedIn = connections.flatMap(children)
  for (const process_ of [...connections, ...loggedIn, pid]) {
    try {
      process.kill(Number(process_), 'SIGKILL')
    } catch {
      // Already gone.
    }
  }
}

/** Starts the stopped server of `dir` again, on the same port. */
export function restartSshd(dir: string): void {
  run(dir)
}
