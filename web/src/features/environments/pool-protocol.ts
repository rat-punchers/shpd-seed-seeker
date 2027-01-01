import type { ParsedSeed } from '../../engine/types'
import { TOTAL_SEEDS } from '../search/traversal'
import { parseMatches } from './protocol'
import { canonicalizePoolQuery } from './query-canonical'
import { MAX_POOL_QUERY_BYTES } from './query-json-parse'

export { MAX_DEPTH as MAX_POOL_SEARCH_DEPTH } from '../query/limits'
export {
  type CanonicalQueryResult,
  canonicalizeClusterQuery,
  canonicalizePoolQuery,
  canonicalizeQuery,
  type QueryPolicy,
} from './query-canonical'
export { MAX_POOL_QUERY_BYTES } from './query-json-parse'
export { MAX_POOL_REQUIREMENTS } from './query-req-schema'

export const POOL_PATH = '/cluster/pool'
export const POOL_STATUS_PATH = '/cluster/pool/status'
export const POOL_CHALLENGE_PATH = '/cluster/pool/challenge'
export const POOL_VERSION = 1
export const CANARY_JOB_ID = '__canary__'
export const MIN_POOL_PACKET_SEEDS = 64
export const MAX_POOL_PACKET_SEEDS = 2_097_152
export const MAX_PACKET_MATCHES = 256

export interface PoolStatusSnapshot {
  volunteers: number
  activeHelpers: number
  searches: number
  rate: number
  packetMs: number
}

type LeaseRef = { jobId: string; leaseId: number }
type MatchList = { matches: ParsedSeed[] }
export type PoolVolunteerRequest =
  | {
      type: 'volunteer'
      version: number
      engine: string
      nativeEngine?: string
      cores: number
      hasGpu?: boolean
      proof?: string
    }
  | ({ type: 'done'; from: number; to: number; elapsedMs: number } & LeaseRef &
      MatchList)
  | ({ type: 'failed' } & LeaseRef)
export type PoolVolunteerEvent =
  | {
      type: 'welcome'
      id: string
      volunteers: number
      searches: number
      packetMs: number
    }
  | ({
      type: 'work'
      startSeed: number
      endSeedExclusive: number
      queryJson?: string
    } & LeaseRef)
  | { type: 'cancel'; jobId: string }
  | { type: 'idle'; volunteers: number }
  | { type: 'error'; message: string }
export type PoolSearcherRequest =
  | {
      type: 'submit'
      version: number
      engine: string
      queryJson: string
      probability: number
      startSeed: number
      challenge: string
      nonce: string
    }
  | { type: 'withdraw'; jobId: string }
  | ({ type: 'reject' } & LeaseRef)
export type PoolSearcherEvent =
  | { type: 'accepted'; jobId: string; volunteers: number }
  | ({
      type: 'batch'
      tested: number
      helpers: number
      rate: number
    } & LeaseRef &
      MatchList)
  | {
      type: 'status'
      jobId: string
      helpers: number
      rate: number
      volunteers: number
    }
  | { type: 'error'; message: string }

const isObj = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === 'object' && !Array.isArray(v)
const isInt = (v: unknown, lo: number, hi: number): v is number =>
  typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi
export const isValidPoolProbability = (v: unknown): v is number =>
  typeof v === 'number' && Number.isFinite(v) && v > 0 && v <= 1

const utf8 = new TextEncoder()
export const poolQueryTooLarge = (queryJson: string) =>
  utf8.encode(queryJson).byteLength > MAX_POOL_QUERY_BYTES

export function validatePoolQuery(queryJson: unknown): string | null {
  const result = canonicalizePoolQuery(queryJson)
  return result.ok ? null : result.error
}

export function validPoolDone(
  input: unknown
): Extract<PoolVolunteerRequest, { type: 'done' }> | null {
  if (!isObj(input) || input.type !== 'done') return null
  const { jobId, leaseId, from, to, elapsedMs, matches: raw } = input
  const ok =
    typeof jobId === 'string' &&
    jobId.length > 0 &&
    isInt(leaseId, 1, Number.MAX_SAFE_INTEGER) &&
    isInt(from, 0, TOTAL_SEEDS - 1) &&
    isInt(to, from + 1, Math.min(TOTAL_SEEDS, from + MAX_POOL_PACKET_SEEDS)) &&
    typeof elapsedMs === 'number' &&
    Number.isFinite(elapsedMs) &&
    elapsedMs >= 0
  if (!ok) return null
  const matches = parseMatches(raw, from, to, MAX_PACKET_MATCHES)
  if (!matches) return null
  const ms = Math.max(1, Math.round(elapsedMs))
  return { type: 'done', jobId, leaseId, from, to, elapsedMs: ms, matches }
}

export async function fetchPoolStatus(
  origin = typeof location !== 'undefined' ? location.origin : '',
  signal?: AbortSignal
): Promise<PoolStatusSnapshot | null> {
  if (!origin) return null
  try {
    const res = await fetch(`${origin}${POOL_STATUS_PATH}`, { signal })
    const d = res.ok
      ? ((await res.json()) as Partial<PoolStatusSnapshot>)
      : null
    if (!d || typeof d.volunteers !== 'number') return null
    const { activeHelpers = 0, searches = 0, rate = 0, packetMs = 60_000 } = d
    return { volunteers: d.volunteers, activeHelpers, searches, rate, packetMs }
  } catch {
    return null
  }
}

export function poolWsUrl(origin: string): string {
  const url = new URL(POOL_PATH, origin)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  return url.href
}
