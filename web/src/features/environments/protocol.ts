import type { ParsedSeed } from '../../engine/types'
import { RESULT_CAP } from '../search/coordinator-state'
import { type SeedRange, TOTAL_SEEDS } from '../search/traversal'
import type { SearchSummary } from './community'
import { isKnownTrinketId } from './query-catalog'

export const VERSION = 1
export const MAX_WORKERS = 1024
export const MAX_RANGE_SEEDS = 16_777_216
export const MAX_NAME = 40
export const MAX_TITLE = 80
export const MAX_FRAME_BYTES = 512 * 1024
export const MAX_BUFFERED_BYTES = 2 * 1024 * 1024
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

const BAD_LABEL_RE =
  /(?:[\p{Cf}\p{Cc}\p{Zl}\p{Zp}\u115F\u1160\u180E\u2800\u3164\uFFA0]|\u034F)/u

export function validLabel(text: unknown, max: number): text is string {
  if (typeof text !== 'string' || text.length > max * 4 || !text.isWellFormed())
    return false
  if (BAD_LABEL_RE.test(text)) return false
  const trimmed = text.normalize('NFC').trim()
  if (trimmed.length === 0 || trimmed.length > max) return false
  // Stacked accents draw over neighbouring rows. Real scripts stack up to
  // three marks (Vietnamese uses two), and may use many across a title.
  return !/\p{M}{4}/u.test(trimmed.normalize('NFD'))
}

export const validPeerId = (id: unknown): id is string =>
  typeof id === 'string' && /^[A-Za-z0-9._-]{1,64}$/.test(id)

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

export const joinUrl = (origin: string, token: string, room?: string) =>
  new URL(
    `${room ? `${JOIN_PATH}?room=${room}` : JOIN_PATH}#join=${token}`,
    origin
  ).href

export const validPeer = (peer: Environment) =>
  !!peer &&
  validPeerId(peer.id) &&
  peer.id !== 'local' &&
  validName(peer.name) &&
  validCount(peer.capacity) &&
  validCount(peer.workers, peer.capacity) &&
  typeof peer.online === 'boolean' &&
  typeof peer.enabled === 'boolean' &&
  ['native', 'browser', 'headless'].includes(peer.kind)

export function seedToCode(seed: number): string {
  if (!Number.isSafeInteger(seed) || seed < 0 || seed >= TOTAL_SEEDS)
    throw new RangeError('Invalid seed')
  let value = seed
  let code = ''
  for (let digit = 0; digit < 9; digit++) {
    if (digit === 3 || digit === 6) code = `-${code}`
    code = String.fromCharCode(65 + (value % 26)) + code
    value = Math.floor(value / 26)
  }
  return code
}

export function parseMatch(
  entry: unknown,
  from: number,
  to: number
): ParsedSeed | undefined {
  if (!entry || typeof entry !== 'object' || Array.isArray(entry)) return
  const { code, value, selectedTrinket } = entry as Partial<ParsedSeed>
  if (
    !Object.hasOwn(entry, 'code') ||
    !Object.hasOwn(entry, 'value') ||
    !Object.hasOwn(entry, 'selectedTrinket') ||
    typeof value !== 'number' ||
    !Number.isSafeInteger(value) ||
    !Number.isSafeInteger(from) ||
    !Number.isSafeInteger(to) ||
    from < 0 ||
    to > TOTAL_SEEDS ||
    value < from ||
    value >= to ||
    code !== seedToCode(value) ||
    (selectedTrinket !== null && !isKnownTrinketId(selectedTrinket))
  )
    return
  return { code, value, selectedTrinket }
}

/** A prefix reports each matching seed once, in traversal order. */
export function parseMatches(
  entries: unknown,
  from: number,
  to: number,
  cap: number
): ParsedSeed[] | undefined {
  if (!Array.isArray(entries) || entries.length > Math.min(cap, to - from))
    return
  const matches: ParsedSeed[] = []
  let previous = from - 1
  for (const entry of entries) {
    const parsed = parseMatch(entry, from, to)
    if (!parsed || parsed.value <= previous) return
    previous = parsed.value
    matches.push(parsed)
  }
  return matches
}

export function parseReport(report: unknown): Report | undefined {
  if (!report || typeof report !== 'object' || Array.isArray(report)) return
  const value = report as Partial<Report>
  const job = value.job
  if (
    !Object.hasOwn(report, 'type') ||
    !Object.hasOwn(report, 'job') ||
    typeof job !== 'number' ||
    !Number.isSafeInteger(job) ||
    job >= 0
  )
    return
  if (value.type === 'failed') return { type: 'failed', job }
  if (value.type !== 'progress') return
  const { from, to, matches: entries } = value
  if (
    !Object.hasOwn(report, 'from') ||
    !Object.hasOwn(report, 'to') ||
    !Object.hasOwn(report, 'matches') ||
    typeof from !== 'number' ||
    !Number.isSafeInteger(from) ||
    typeof to !== 'number' ||
    !Number.isSafeInteger(to) ||
    from < 0 ||
    from >= to ||
    to > TOTAL_SEEDS ||
    to - from > MAX_RANGE_SEEDS
  )
    return
  const matches = parseMatches(entries, from, to, RESULT_CAP)
  if (!matches) return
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
