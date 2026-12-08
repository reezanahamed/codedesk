import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'
import type { AppError, ConnectionId, HostId, SessionId } from './types'

/** Rust command names for the `ssh` domain (src-tauri/src/commands/ssh.rs). */
export const SSH_COMMANDS = {
  list: 'ssh_hosts_list',
  config: 'ssh_hosts_config',
  save: 'ssh_hosts_save',
  remove: 'ssh_hosts_remove',
  connect: 'ssh_connect',
  disconnect: 'ssh_disconnect',
  retryNow: 'ssh_retry_now',
  roundTrip: 'ssh_round_trip',
  sessions: 'ssh_sessions',
  sessionStop: 'ssh_session_stop',
  installHelper: 'ssh_install_helper',
  helperHosts: 'ssh_helper_hosts',
  removeHelper: 'ssh_remove_helper',
  answer: 'ssh_answer',
  home: 'ssh_home',
  folders: 'ssh_folders',
} as const

/** Events (src-tauri/src/events.rs). */
export const SSH_STATE_EVENT = 'ssh://state'
export const SSH_QUESTION_EVENT = 'ssh://question'
export const SSH_QUESTION_CLOSED_EVENT = 'ssh://question-closed'

/** How to log in (Rust: `core_ssh::AuthMethod`). */
export type AuthMethod = { kind: 'agent' } | { kind: 'key'; path: string } | { kind: 'password' }

/** A server without an id yet. */
export interface SshHostFields {
  name: string
  host: string
  port: number
  user: string
  auth: AuthMethod
}

/** A saved server (Rust: `core_ssh::SshHost`). No secrets. */
export interface SshHost extends SshHostFields {
  id: HostId
}

/** Rust: `ConfigEntry`. */
export interface SshConfigEntry {
  /** Ready to save; its id is not saved yet. */
  host: SshHost
  /** Only reachable through another server: not possible yet. */
  needsProxy: boolean
}

/** What `~/.ssh/config` and this computer say (Rust: `SshConfigInfo`). */
export interface SshConfigInfo {
  hosts: SshConfigEntry[]
  defaultAuth: AuthMethod
  user: string
}

/** Rust: `core_ssh::ConnectionState`. */
export type ConnectionState =
  | { kind: 'connecting' }
  | { kind: 'connected' }
  | { kind: 'reconnecting'; attempt: number; attempts: number; waitMs: number }
  | { kind: 'disconnected'; error: AppError | null }

/** Do terminals keep running when the connection breaks? (Rust: `core_ssh::HelperState`) */
export type HelperState =
  { kind: 'unknown' | 'active' | 'declined' } | { kind: 'unavailable'; message: string }

/** Runs on a server and isn't shown here (Rust: `core_ssh::RunningSession`). */
export interface RunningSession {
  sessionId: SessionId
  folder: string | null
  /** null = not known. */
  program: string | null
  isShell: boolean
  runningMs: number
  /** Since its last output. */
  quietMs: number
  /** Another app shows it. */
  elsewhere: boolean
}

/** Payload of `ssh://state` (Rust: `core_ssh::ConnectionInfo`). */
export interface ConnectionInfo {
  connectionId: ConnectionId
  hostId: HostId
  name: string
  state: ConnectionState
  helper: HelperState
}

/** A server's key (Rust: `core_ssh::SavedKey`). */
export interface ServerKey {
  algorithm: string
  /** `SHA256:…` */
  fingerprint: string
}

/** Rust: `core_ssh::Question`. */
export type Question =
  | { kind: 'trustHost'; key: ServerKey }
  | { kind: 'identityChanged'; saved: ServerKey[]; now: ServerKey }
  | { kind: 'passphrase'; path: string; again: boolean }
  | { kind: 'password'; again: boolean }
  | { kind: 'installHelper'; bytes: number }
  | { kind: 'server'; text: string; echo: boolean }

/** Payload of `ssh://question` (Rust: `SshQuestionPayload`). */
export interface SshQuestion {
  questionId: number
  hostName: string
  /** `user@host`. */
  address: string
  question: Question
}

/** Rust: `SshAnswer`. */
export type SshAnswer =
  { kind: 'no' } | { kind: 'yes' } | { kind: 'secret'; text: string; remember: boolean }

export function sshHostsList(): Promise<SshHost[]> {
  return call<SshHost[]>(SSH_COMMANDS.list)
}

export function sshHostsConfig(): Promise<SshConfigInfo> {
  return call<SshConfigInfo>(SSH_COMMANDS.config)
}

/** Add a server (`id` null) or change one. Resolves to what was saved. */
export function sshHostsSave(host: SshHostFields & { id: HostId | null }): Promise<SshHost> {
  return call<SshHost>(SSH_COMMANDS.save, { host })
}

/** Also ends its connection and forgets its saved password. */
export function sshHostsRemove(hostId: HostId): Promise<void> {
  return call<void>(SSH_COMMANDS.remove, { hostId })
}

/** Resolves when logged in; questions come as events meanwhile. */
export function sshConnect(hostId: HostId): Promise<ConnectionId> {
  return call<ConnectionId>(SSH_COMMANDS.connect, { hostId })
}

/** End a connection, or cancel connecting. */
export function sshDisconnect(connectionId: ConnectionId): Promise<void> {
  return call<void>(SSH_COMMANDS.disconnect, { connectionId })
}

export function sshRetryNow(connectionId: ConnectionId): Promise<void> {
  return call<void>(SSH_COMMANDS.retryNow, { connectionId })
}

/** Programs on the server that aren't shown here, oldest first. */
export function sshSessions(connectionId: ConnectionId): Promise<RunningSession[]> {
  return call<RunningSession[]>(SSH_COMMANDS.sessions, { connectionId })
}

/** End a program that isn't shown here. */
export function sshSessionStop(connectionId: ConnectionId, sessionId: SessionId): Promise<void> {
  return call<void>(SSH_COMMANDS.sessionStop, { connectionId, sessionId })
}

/** Ask to install the helper after all. */
export function sshInstallHelper(connectionId: ConnectionId): Promise<void> {
  return call<void>(SSH_COMMANDS.installHelper, { connectionId })
}

/** A server where the app has seen its helper (Rust: `core_config::HelperHost`). */
export interface HelperHost {
  hostId: HostId
  name: string
  version: string
}

/** Servers with the helper, by name (Settings → SSH). */
export function sshHelperHosts(): Promise<HelperHost[]> {
  return call<HelperHost[]>(SSH_COMMANDS.helperHosts)
}

/**
 * Take the helper off a connected server: the programs it keeps end and
 * `~/.aterm` is deleted.
 */
export function sshRemoveHelper(connectionId: ConnectionId, hostId: HostId): Promise<void> {
  return call<void>(SSH_COMMANDS.removeHelper, { connectionId, hostId })
}

export function sshAnswer(questionId: number, answer: SshAnswer): Promise<void> {
  return call<void>(SSH_COMMANDS.answer, { questionId, answer })
}

export function onSshState(handler: (info: ConnectionInfo) => void): Promise<() => void> {
  return guard(() => listen<ConnectionInfo>(SSH_STATE_EVENT, (event) => handler(event.payload)))
}

export function onSshQuestion(handler: (question: SshQuestion) => void): Promise<() => void> {
  return guard(() => listen<SshQuestion>(SSH_QUESTION_EVENT, (event) => handler(event.payload)))
}

export function onSshQuestionClosed(handler: (questionId: number) => void): Promise<() => void> {
  return guard(() => listen<number>(SSH_QUESTION_CLOSED_EVENT, (event) => handler(event.payload)))
}

/** Milliseconds to the server and back. */
export function sshRoundTrip(connectionId: ConnectionId): Promise<number> {
  return call<number>(SSH_COMMANDS.roundTrip, { connectionId })
}

/** The folders in a server folder (Rust: `ServerFolders`). */
export interface ServerFolders {
  /** Canonical path of the folder. */
  path: string
  /** Names of the folders in it, sorted like the file panel. */
  folders: string[]
}

/** The user's home folder on the server of a connection. */
export function sshHome(connectionId: ConnectionId): Promise<string> {
  return call<string>(SSH_COMMANDS.home, { connectionId })
}

/** The folders in `path` on the server (folder picker, screen 19). */
export function sshFolders(connectionId: ConnectionId, path: string): Promise<ServerFolders> {
  return call<ServerFolders>(SSH_COMMANDS.folders, { connectionId, path })
}
