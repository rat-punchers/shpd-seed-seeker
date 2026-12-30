import type { ParsedSeed } from '../../engine/types'
import { type SeedRange, TOTAL_SEEDS } from '../search/traversal'
import type { SearchSummary } from './community'

export const VERSION = 1
export const MAX_WORKERS = 1024
export const MAX_RANGE_SEEDS = 16_777_216
export const MAX_NAME = 40
export const MAX_TITLE = 80
export const MAX_FRAME_BYTES = 512 * 1024
export const HEARTBEAT_MS = 5_000
export const TIMEOUT_MS = HEARTBEAT_MS * 4
export const SOCKET_PATH = '/cluster/socket'
export const INFO_PATH = '/cluster/info'
export const ROOMS_PATH = '/cluster/rooms'
export const LOBBY_PATH = '/cluster/lobby'
export const JOIN_PATH = '/join'
export const HELP_PATH = '/help'

export interface Device {
  name: string
  capacity: number
  kind: 'browser' | 'headless' | 'native'
}

export interface Environment extends Device {
  id: string
  workers: number
  enabled: boolean
  online: boolean
}

export interface CommunityInvite {
  token: string
}

export interface CommunityState {
  invite: CommunityInvite | null
  listed: boolean
  title: string
}

export interface PublicSearchListing {
  room: string
  joinToken: string
  title: string
  helpers: number
  searching: boolean
  updatedAt: number
  summary?: SearchSummary
}
export type HostCredentials =
  | { role: 'host'; token: string; generation: string }
  | { role: 'host'; token: string; resume: true }

/** Only an explicit open can replace the current controller. */
export function claimHost(token: string) {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  const generation = Array.from(bytes, (b) =>
    b.toString(16).padStart(2, '0')
  ).join('')
  return { role: 'host', token, generation } as const
}

export type Credentials =
  | HostCredentials
  | { role: 'resume'; token: string; proof?: string }
  | { role: 'join'; token?: string; device: Device; proof?: string }

export type Hello = Credentials & {
  type: 'hello'
  version: number
  engine: string
}

/** One contiguous, exclusive assignment to a single CPU slot. */
export interface Assignment {
  type: 'scan'
  slot: number
  job: number
  range: SeedRange
  queryJson: string
}

export type Command = Assignment | { type: 'stop'; slot?: number }

/** A report commits the entire [from, to) prefix together with its matches. */
export type Report =
  | {
      type: 'progress'
      job: number
      from: number
      to: number
      matches: ParsedSeed[]
    }
  | { type: 'failed'; job: number }

export type HostRequest =
  | {
      type: 'community'
      enabled: boolean
      rotate?: boolean
      listed?: boolean
      title?: string
      searching?: boolean
      summary?: SearchSummary
    }
  | {
      type: 'configure'
      id: string
      workers?: number
      enabled?: boolean
      name?: string
    }
  | { type: 'forget'; id: string }
  | { type: 'send'; id: string; command: Command }

export type HostEvent =
  | { type: 'roster'; peers: Environment[] }
  | {
      type: 'community'
      invite: CommunityInvite | null
      listed: boolean
      title: string
    }
  | { type: 'report'; id: string; report: Report }

export type HelperEvent =
  | { type: 'paired'; token: string; peer: Environment }
  | { type: 'settings'; peer: Environment }
  | Command

export const validCount = (count: number, max = MAX_WORKERS) =>
  Number.isInteger(count) && count > 0 && count <= max

export function validLabel(text: unknown, max: number): text is string {
  if (typeof text !== 'string') return false
  const trimmed = text.trim()
  return (
    trimmed.length > 0 &&
    trimmed.length <= max &&
    [...trimmed].every((char) => {
      const code = char.charCodeAt(0)
      return code >= 32 && (code < 127 || code > 159)
    })
  )
}

export const validName = (name: string) => validLabel(name, MAX_NAME)
export const validTitle = (title: unknown): title is string =>
  validLabel(title, MAX_TITLE)

export const validToken = (token: string) =>
  typeof token === 'string' && /^[a-zA-Z0-9_-]{32}$/.test(token)

export const validRoom = (room: unknown): room is string =>
  typeof room === 'string' && /^[a-zA-Z0-9_-]{24}$/.test(room)

export function socketPath(room?: string) {
  return room ? `${SOCKET_PATH}?room=${room}` : SOCKET_PATH
}

export function joinUrl(origin: string, token: string, room?: string) {
  const path = room ? `${JOIN_PATH}?room=${room}` : JOIN_PATH
  return new URL(`${path}#join=${token}`, origin).href
}

export const validPeer = (peer: Environment) =>
  !!peer &&
  typeof peer.id === 'string' &&
  peer.id.length > 0 &&
  peer.id.length <= 128 &&
  peer.id !== 'local' &&
  validName(peer.name) &&
  validCount(peer.capacity) &&
  validCount(peer.workers, peer.capacity) &&
  typeof peer.online === 'boolean' &&
  typeof peer.enabled === 'boolean' &&
  ['native', 'browser', 'headless'].includes(peer.kind)

export function parseMatch(
  entry: unknown,
  from: number,
  to: number
): ParsedSeed | undefined {
  if (!entry || typeof entry !== 'object') return undefined
  const row = entry as Partial<ParsedSeed>
  if (
    typeof row.code !== 'string' ||
    row.code.length === 0 ||
    row.code.length > 64 ||
    [...row.code].length > 32
  )
    return undefined
  if (
    !Number.isSafeInteger(row.value) ||
    (row.value as number) < from ||
    (row.value as number) >= to
  )
    return undefined
  const trinket = row.selectedTrinket
  if (
    trinket !== null &&
    (typeof trinket !== 'string' ||
      trinket.length === 0 ||
      trinket.length > 128 ||
      [...trinket].length > 64)
  )
    return undefined
  return {
    code: row.code,
    value: row.value as number,
    selectedTrinket: trinket,
  }
}

export function parseReport(report: unknown): Report | undefined {
  if (!report || typeof report !== 'object') return undefined
  const value = report as Partial<Report>
  if (!Number.isSafeInteger(value.job) || (value.job as number) >= 0)
    return undefined
  const job = value.job as number
  if (value.type === 'failed') return { type: 'failed', job }
  if (
    value.type !== 'progress' ||
    !Number.isSafeInteger(value.from) ||
    !Number.isSafeInteger(value.to) ||
    !Array.isArray(value.matches)
  )
    return undefined
  const from = value.from as number
  const to = value.to as number
  if (from < 0 || from >= to || to > TOTAL_SEEDS) return undefined
  const matches: ParsedSeed[] = []
  for (const entry of value.matches) {
    const parsed = parseMatch(entry, from, to)
    if (!parsed) return undefined
    matches.push(parsed)
  }
  return { type: 'progress', job, from, to, matches }
}

export const validSlot = (slot: number, max: number) =>
  Number.isInteger(slot) && slot >= 0 && slot < max

export function validAssignment(task: Assignment, max: number) {
  const range = task.range
  return (
    Number.isSafeInteger(task.job) &&
    task.job < 0 &&
    validSlot(task.slot, max) &&
    typeof task.queryJson === 'string' &&
    task.queryJson.trim().length > 0 &&
    range &&
    Number.isSafeInteger(range.startSeed) &&
    Number.isSafeInteger(range.endSeedExclusive) &&
    range.startSeed >= 0 &&
    range.startSeed < range.endSeedExclusive &&
    range.endSeedExclusive <= TOTAL_SEEDS &&
    range.endSeedExclusive - range.startSeed <= MAX_RANGE_SEEDS
  )
}
