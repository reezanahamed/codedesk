import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'
import type { FolderRef, SessionId } from './types'

/** Rust command names for the `agent` domain (src-tauri/src/commands/agents.rs). */
export const AGENT_COMMANDS = {
  signals: 'agent_signals',
  installed: 'agents_installed',
  changedBy: 'agent_changed_by',
  notify: 'agent_notify',
  continueCommand: 'agent_continue_command',
} as const

/** Events (src-tauri/src/events.rs). */
export const AGENT_STATE_EVENT = 'agent://state'
export const AGENT_NOT_FOUND_EVENT = 'agent://not-found'
export const AGENT_OPEN_EVENT = 'agent://open'

/** What the agent in a tab is doing (ui-spec §5.5; Rust: `core_agents::AgentState`). */
export type AgentState = 'shell' | 'idle' | 'working' | 'needs' | 'done' | 'error'

/** What an agent needs from you (Rust: `core_agents::NeedKind`). */
export type NeedKind = 'permission' | 'question' | 'auth'

/** Payload of `agent://state` (Rust: `AgentStatePayload`). */
export interface AgentStateChange {
  sessionId: SessionId
  /** Agent id (`claude`); null = plain shell. */
  agent: string | null
  state: AgentState
  kind: NeedKind | null
  /** The agent's own words, for `needs`. */
  message: string | null
}

/** Payload of `agent://not-found`. */
export interface AgentNotFound {
  sessionId: SessionId
  agent: string
}

/** An escape sequence seen in the output (Rust: `core_agents::AgentSignal`). */
export type AgentSignal =
  | { type: 'status'; payload: string }
  | { type: 'title'; text: string }
  | { type: 'notification'; text: string }
  | { type: 'bell' }
  | { type: 'promptStart' }
  | { type: 'reset' }

/** One row of the Agents list (Rust: `core_agents::AgentInfo`). */
export interface AgentInfo {
  id: string
  installed: boolean
  version: string | null
  /** Must be installed first. */
  missing: { label: string; url: string } | null
}

/** Rust: `core_agents::SetupAction`. */
export type SetupAction = 'install' | 'update'

/** What an `install · <agent>` tab runs (Rust: `PtySetup`). */
export interface AgentSetup {
  agent: string
  action: SetupAction
}

/** Escape sequences of a session, oldest first. Call in order, one at a time. */
export function agentSignals(sessionId: SessionId, signals: AgentSignal[]): Promise<void> {
  return call<void>(AGENT_COMMANDS.signals, { sessionId, signals })
}

/** Which agents are installed. Takes a moment (starts the user's shell). */
export function agentsInstalled(): Promise<AgentInfo[]> {
  return call<AgentInfo[]>(AGENT_COMMANDS.installed)
}

/** Agents that were working when the file was last changed (none for server files). */
export function agentChangedBy(
  folder: FolderRef,
  path: string,
  modifiedMs: number,
): Promise<string[]> {
  return call<string[]>(AGENT_COMMANDS.changedBy, { ...folder, path, modifiedMs })
}

/** Show a system notification; a click on it sends `agent://open`. */
export function agentNotify(sessionId: SessionId, title: string, body: string): Promise<void> {
  return call<void>(AGENT_COMMANDS.notify, { sessionId, title, body })
}

/** Listen for agent state changes. Resolves to a function that stops listening. */
export function onAgentState(handler: (change: AgentStateChange) => void): Promise<() => void> {
  return guard(() => listen<AgentStateChange>(AGENT_STATE_EVENT, (event) => handler(event.payload)))
}

/** Listen for "command not found" of an agent the app can install. */
export function onAgentNotFound(handler: (found: AgentNotFound) => void): Promise<() => void> {
  return guard(() =>
    listen<AgentNotFound>(AGENT_NOT_FOUND_EVENT, (event) => handler(event.payload)),
  )
}

/** Listen for clicks on system notifications. */
export function onAgentOpen(handler: (sessionId: SessionId) => void): Promise<() => void> {
  return guard(() =>
    listen<{ sessionId: SessionId }>(AGENT_OPEN_EVENT, (event) => handler(event.payload.sessionId)),
  )
}

/** What continues the agent's last conversation (`claude --continue`); null = none known. */
export function agentContinueCommand(agent: string): Promise<string | null> {
  return call<string | null>(AGENT_COMMANDS.continueCommand, { agent })
}
