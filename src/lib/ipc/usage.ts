import { listen } from '@tauri-apps/api/event'
import { call, guard } from './invoke'
import type { SessionId } from './types'

/** Rust command names for the `usage` domain (src-tauri/src/commands/usage.rs). */
export const USAGE_COMMANDS = {
  get: 'usage_get',
  connectClaude: 'usage_connect_claude',
  disconnectClaude: 'usage_disconnect_claude',
  sessions: 'usage_sessions',
  context: 'usage_context',
} as const

/** Events (src-tauri/src/events.rs). */
export const USAGE_UPDATED_EVENT = 'usage://updated'
export const USAGE_SESSIONS_EVENT = 'usage://sessions'

/** One limit (Rust: `core_usage::UsageWindow`). */
export interface UsageWindow {
  /** Length of the window: 300 = 5 hours, 10080 = a week. */
  minutes: number
  usedPercent: number
  /** Unix ms. */
  resetsAtMs: number | null
}

/** The limits of one agent (Rust: `core_usage::AgentUsage`). */
export interface AgentUsage {
  agent: string
  /** Claude needs the user's permission first. */
  connected: boolean
  /** May also show model, effort and context (false: connected before v0.4.1). */
  sessionInfo: boolean
  /** Shortest first; empty = nothing known yet. */
  windows: UsageWindow[]
  /** When the agent last reported (Unix ms). */
  updatedAtMs: number | null
}

/** The agent in one terminal (Rust: `core_usage::SessionInfo`). */
export interface SessionInfo {
  sessionId: SessionId
  agent: string
  /** Its session was found; false: the rest is null. */
  found: boolean
  model: string | null
  effort: string | null
  /** As the agent counts it, 0–100. */
  usedPercent: number | null
  usedTokens: number | null
  windowTokens: number | null
}

/** One part of claude's context (Rust: `core_usage::ContextRow`). */
export interface ContextRow {
  name: string
  tokens: number
  kind: 'used' | 'buffer' | 'free'
}

/** Claude's full context list (Rust: `core_usage::ContextList`). */
export interface ContextList {
  usedTokens: number
  windowTokens: number
  rows: ContextRow[]
}

/** The limits of all agents, in panel order. */
export function usageGet(): Promise<AgentUsage[]> {
  return call<AgentUsage[]>(USAGE_COMMANDS.get)
}

/** Add the helper to Claude's status line setting. Only after the user said yes. */
export function usageConnectClaude(): Promise<AgentUsage[]> {
  return call<AgentUsage[]>(USAGE_COMMANDS.connectClaude)
}

/** Put Claude's status line setting back as it was. */
export function usageDisconnectClaude(): Promise<AgentUsage[]> {
  return call<AgentUsage[]>(USAGE_COMMANDS.disconnectClaude)
}

/** Listen for new limits. Resolves to a function that stops listening. */
export function onUsageUpdated(handler: (usage: AgentUsage[]) => void): Promise<() => void> {
  return guard(() => listen<AgentUsage[]>(USAGE_UPDATED_EVENT, (event) => handler(event.payload)))
}

/** Model, effort and context of every terminal with claude or codex. */
export function usageSessions(): Promise<SessionInfo[]> {
  return call<SessionInfo[]>(USAGE_COMMANDS.sessions)
}

/** Claude's full context list. Takes about 4 seconds: only when the user asks. */
export function usageContext(sessionId: SessionId): Promise<ContextList> {
  return call<ContextList>(USAGE_COMMANDS.context, { sessionId })
}

/** Listen for changed session infos. Resolves to a function that stops listening. */
export function onUsageSessions(handler: (infos: SessionInfo[]) => void): Promise<() => void> {
  return guard(() => listen<SessionInfo[]>(USAGE_SESSIONS_EVENT, (event) => handler(event.payload)))
}
