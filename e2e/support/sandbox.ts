/**
 * A throwaway home for the app under test: its own HOME and XDG folders, so a run
 * never reads or changes the user's real settings, history or agent files
 * (decision #230). The app starts once per run, so there is one sandbox per run.
 */
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir, userInfo } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { newKey, startSshd, stopSshd } from './sshd.ts'

/** Set by the launcher; the workers (separate processes) find the same sandbox. */
const ROOT_VARIABLE = 'ATERM_E2E_ROOT'
/** The test server's port, for the workers. */
const SSHD_PORT_VARIABLE = 'ATERM_E2E_SSHD_PORT'
/** The helper the SSH tests install runs from here on the "server". */
const HELPER_DIR = '.aterm'
/** The app's bundle identifier: its folder in the config folder. */
const APP_ID = 'dev.codedesk.desktop'
/**
 * The id of the old name "aterminal" (decision #251). The sandbox is seeded there,
 * so every run starts like an upgrade: the app must move the folder first.
 */
const OLD_APP_ID = 'dev.aterminal.desktop'
/** `core-config` `STATE_SCHEMA_VERSION`. */
const STATE_VERSION = 1
/** `core-config` `SETTINGS_SCHEMA_VERSION`. */
const SETTINGS_VERSION = 1
/** Who makes the repo's first commit (no git config in the sandbox). */
const GIT_AUTHOR = ['-c', 'user.name=e2e', '-c', 'user.email=e2e@example.invalid']

/** The fake agent, installed as `claude` in the sandbox's `bin` (first on PATH). */
const FAKE_CLAUDE = fileURLToPath(new URL('./fake-claude.sh', import.meta.url))
/** Owner may run it, everyone may read it. */
const PROGRAM_MODE = 0o755

/** A plain folder with a few files, for the tests that open a folder. */
export const PROJECT_NAME = 'project'
/** Files at the top of the project folder. */
export const PROJECT_FILES = ['README.md', 'main.rs'] as const
/** A folder in the project, and the file in it. */
export const PROJECT_SUBFOLDER = { name: 'src', file: 'lib.rs' } as const
/** A git repository with one commit of [`REPO_FILE`]. */
export const REPO_NAME = 'repo'
/** The committed file of the repository. */
export const REPO_FILE = 'tracked.txt'
/** An empty folder at the start; the speed tests fill it (tech-spec §8, 10k entries). */
export const BIG_NAME = 'big'
/** The saved host of the test server. */
export const SERVER_NAME = 'test-server'
/** The login key, in the sandbox's home (`~` is the app's HOME there). */
const LOGIN_KEY = '.ssh/id_ed25519'

/** The test server: its port, and its folder for `stopSshd` / `restartSshd`. */
export interface TestServer {
  port: number
  dir: string
}

export interface Sandbox {
  root: string
  home: string
  /** Programs of the sandbox, first on PATH. */
  bin: string
  project: string
  repo: string
  big: string
  /** The test server; `null` without an `sshd` (the SSH tests skip then). */
  server: TestServer | null
  /** Variables for the app: over `process.env`. */
  env: Record<string, string>
}

/** Paths of the sandbox below `root`. */
function layout(root: string): Sandbox {
  const home = join(root, 'home')
  const bin = join(root, 'bin')
  return {
    root,
    home,
    bin,
    project: join(home, PROJECT_NAME),
    repo: join(home, REPO_NAME),
    big: join(home, BIG_NAME),
    server: knownServer(root),
    env: {
      HOME: home,
      XDG_CONFIG_HOME: join(home, '.config'),
      XDG_DATA_HOME: join(home, '.local', 'share'),
      XDG_STATE_HOME: join(home, '.local', 'state'),
      XDG_CACHE_HOME: join(home, '.cache'),
      PATH: `${bin}:${process.env.PATH ?? ''}`,
    },
  }
}

/** The folder of the test server. */
const serverDir = (root: string) => join(root, 'sshd')

/** The server the launcher started, as the workers see it. */
function knownServer(root: string): TestServer | null {
  const port = Number(process.env[SSHD_PORT_VARIABLE])
  return port ? { port, dir: serverDir(root) } : null
}

/** A login key, and the test server that takes it. */
function startServer(sandbox: Sandbox): TestServer | null {
  const key = join(sandbox.home, LOGIN_KEY)
  mkdirSync(dirname(key), { recursive: true })
  newKey(key)
  const dir = serverDir(sandbox.root)
  const port = startSshd(dir, `${key}.pub`, sandbox.home)
  if (port === null) return null
  process.env[SSHD_PORT_VARIABLE] = String(port)
  return { port, dir }
}

/** The saved host of the test server (`core-ssh` `SshHost`). */
function serverHost(server: TestServer) {
  return {
    id: randomUUID(),
    name: SERVER_NAME,
    host: '127.0.0.1',
    port: server.port,
    user: userInfo().username,
    auth: { kind: 'key', path: `~/${LOGIN_KEY}` },
  }
}

/** Writes `text` to `path`, with its folders. */
function write(path: string, text: string): void {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, text)
}

/** The folders the tests open. */
function seedFolders(sandbox: Sandbox): void {
  for (const file of PROJECT_FILES) write(join(sandbox.project, file), `${file}\n`)
  const { name, file } = PROJECT_SUBFOLDER
  write(join(sandbox.project, name, file), `${file}\n`)

  mkdirSync(sandbox.big)

  write(join(sandbox.repo, REPO_FILE), 'first\n')
  const git = (...args: string[]) =>
    execFileSync('git', [...GIT_AUTHOR, ...args], {
      cwd: sandbox.repo,
      env: { ...process.env, ...sandbox.env },
    })
  git('init', '-q')
  git('add', '-A')
  git('commit', '-q', '-m', 'first')
}

/**
 * What the app finds at its start: recent folders, no first-run questions, no WebGL.
 * In the old app's folder (see `OLD_APP_ID`).
 */
function seedConfig(sandbox: Sandbox): void {
  const dir = join(sandbox.env.XDG_CONFIG_HOME, OLD_APP_ID)
  const now = Date.now()
  const state = {
    version: STATE_VERSION,
    values: {
      'claude-usage-asked': true,
      'claude-session-info-asked': true,
      recent_folders: [
        { path: sandbox.project, openedAt: now },
        { path: sandbox.repo, openedAt: now },
        { path: sandbox.big, openedAt: now },
      ],
      ssh_hosts: sandbox.server ? [serverHost(sandbox.server)] : [],
    },
  }
  write(join(dir, 'state.json'), JSON.stringify(state, null, 2))
  // Without WebGL xterm draws text in the page, so tests can read the terminal.
  const settings = { version: SETTINGS_VERSION, terminal: { gpu: false } }
  write(join(dir, 'settings.json'), JSON.stringify(settings, null, 2))
}

/** A file of the app's config folder in the sandbox, e.g. `settings.json`. */
export function configFile(name: string): string {
  return join(sandbox().env.XDG_CONFIG_HOME, APP_ID, name)
}

/** The run's sandbox: made by the first caller (the launcher), found by the rest. */
export function sandbox(): Sandbox {
  const known = process.env[ROOT_VARIABLE]
  if (known) return layout(known)
  // Canonical: the app stores canonical paths, and /tmp may be a link.
  const made = layout(realpathSync(mkdtempSync(join(tmpdir(), 'aterm-e2e-'))))
  for (const [name, dir] of Object.entries(made.env)) {
    if (name !== 'PATH') mkdirSync(dir, { recursive: true })
  }
  mkdirSync(made.bin)
  const claude = join(made.bin, 'claude')
  copyFileSync(FAKE_CLAUDE, claude)
  chmodSync(claude, PROGRAM_MODE)
  seedFolders(made)
  const server = startServer(made)
  const withServer = { ...made, server }
  seedConfig(withServer)
  process.env[ROOT_VARIABLE] = made.root
  return withServer
}

/**
 * At the end of the run: stops the test server and a helper a test left running
 * on it, and deletes the sandbox.
 */
export function removeSandbox(): void {
  const root = process.env[ROOT_VARIABLE]
  if (!root) return
  stopSshd(serverDir(root))
  try {
    execFileSync('pkill', ['-KILL', '-f', join(root, 'home', HELPER_DIR)])
  } catch {
    // None was running.
  }
  rmSync(root, { recursive: true, force: true })
}
