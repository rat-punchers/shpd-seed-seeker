import { MAX_PUBLIC_RATE } from '../src/features/environments/community'
import type {
  PoolSearcherEvent,
  PoolVolunteerEvent,
} from '../src/features/environments/pool-protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import type { MatchSample } from './pool-searcher'
import type {
  EmptyLeaseRecord,
  LeaseAudit,
  SpotCheckDispute,
  SpotCheckSeed,
} from './pool-spotcheck'
import { type CfWebSocket, safeSend } from './types'

export {
  fetchEngineManifest,
  loadOrCreatePowSecret,
  pushPoolCredits,
  syncPoolAlarm,
} from './pool-io'

export const JOBS_KEY = 'jobs'
export const META_KEY = 'meta'
export const POW_SECRET_KEY = 'pow_secret'
export const POOL_ALARM_MS = 5 * 60_000
export const PENDING_TIMEOUT_MS = 5_000
export const MIN_LEASE_ALARM_MS = 30_000
export const MAX_JOB_TTL_MS = 2 * 60 * 60_000
export const MAX_POOL_JOBS = 64
export const MAX_VOLUNTEERS = 2_000
export const MAX_VOLUNTEER_RATE = 5_000_000
export const MAX_JOBS_PER_IP = 2
export const MAX_VOLUNTEERS_PER_IP = 8
export const MAX_LEASE_RECEIPTS = 4_096
export const MAX_PERSISTED_RECEIPTS = 512
export const LEASE_RECEIPT_TTL_MS = 10 * 60_000
export const MAX_REJECTS_PER_JOB = 10
export const QUARANTINE_TTL_MS = 60 * 60_000
export const MAX_QUARANTINED = 512
export const MAX_REISSUE_PERSIST = 64
export const MAX_REISSUE_MEMORY = 256
export const MAX_JOB_FAILED_VOLUNTEERS = 3
export const RATE_WINDOW_SECS = 90

export const jobStorageKey = (jobId: string) => `job:${jobId}`

export interface SeedRange {
  startSeed: number
  endSeedExclusive: number
}

export interface PoolLease {
  jobId: string
  leaseId: number
  startSeed: number
  endSeedExclusive: number
  issuedAt: number
  expiresAt: number
  canary?: boolean
  expectedSeed?: number
  expectedCode?: string
  spotCheck?: { expectedSeed: number; expectedCode: string }
  auditOf?: LeaseAudit
}

export interface LeaseReceipt {
  volId: string
  contributor?: string
  clientHash?: string
  jobId: string
  startSeed: number
  endSeedExclusive: number
  matchCount: number
  tested: number
  computeMs: number
  at: number
  expiresAt: number
}

export interface StoredPoolJob {
  jobId: string
  searcherId: string
  clientHash?: string
  queryJson: string
  probability?: number
  cursor: number
  computeMs: number
  actualComputeMs?: number
  matchesFound: number
  tested: number
  createdAt: number
  rejectCount?: number
  completedPackets?: number
  reissue?: SeedRange[]
}

export interface StoredPoolMeta {
  nextLease: number
  jobIds: string[]
  credits?: Array<[string, number]>
  spentSalts?: Array<[string, number]>
  receipts?: Array<[number, LeaseReceipt]>
  quarantined?: Array<[string, number]>
  rejectors?: Array<[string, string[]]>
  lastCreditFlush?: number
}

export interface LegacyStoredPoolState {
  jobs: StoredPoolJob[]
  nextLease?: number
  credits?: Array<[string, number]>
  spentSalts?: Array<[string, number]>
}

export interface RateRing {
  tested: Float64Array
  secs: Float64Array
}

export interface LeaseOutcome {
  ok: boolean
  tested: number
  canary?: boolean
  spotCheck?: boolean
  audit?: boolean
  expectedSeed?: number
  quarantine?: boolean
  subMinPartial?: boolean
  creditBlocked?: boolean
  computeMs?: number
  job?: PoolJob
  quarantineAccused?: SpotCheckDispute
}

export interface PoolJob extends StoredPoolJob {
  actualComputeMs: number
  reissue: SeedRange[]
  activeLeases: number
  rateRing: RateRing
  failedVolunteers: Set<string>
  excludedVolunteers: Set<string>
  spotChecks: SpotCheckSeed[]
  recentEmpty: EmptyLeaseRecord[]
  matchSamples: MatchSample[]
  rejectCount: number
  completedPackets: number
}

export interface VolunteerAttachment {
  kind: 'volunteer'
  id: string
  cores: number
  hasGpu: boolean
  contributor?: string
  clientHash?: string
  rate: number
  canariesPassed: number
  packetsDone: number
  nextCanaryAt?: number
  forceCanary?: boolean
  rejectStrikes?: number
  rejectorHashes?: string[]
  consecutiveTimeouts?: number
  quarantined?: boolean
  lease?: PoolLease
}

export interface SearcherAttachment {
  kind: 'searcher'
  id: string
  jobId?: string
  clientHash?: string
}

export type PoolSocketAttachment =
  | { kind: 'pending'; id: string; connectedAt: number; clientHash?: string }
  | VolunteerAttachment
  | SearcherAttachment

export function targetPacketMs(volunteers: number): number {
  return volunteers <= 300 ? 30_000 : volunteers <= 1_000 ? 60_000 : 90_000
}

export const createRateRing = (): RateRing => ({
  tested: new Float64Array(RATE_WINDOW_SECS),
  secs: new Float64Array(RATE_WINDOW_SECS),
})

export function recordJobTested(job: PoolJob, now: number, tested: number) {
  if (tested <= 0) return
  const sec = Math.floor(now / 1000)
  const slot = ((sec % RATE_WINDOW_SECS) + RATE_WINDOW_SECS) % RATE_WINDOW_SECS
  if (job.rateRing.secs[slot] === sec)
    job.rateRing.tested[slot] = (job.rateRing.tested[slot] ?? 0) + tested
  else {
    job.rateRing.secs[slot] = sec
    job.rateRing.tested[slot] = tested
  }
}

export function jobRate(job: PoolJob, now: number): number {
  const nowSec = Math.floor(now / 1000)
  const cutoff = nowSec - RATE_WINDOW_SECS + 1
  let totalTested = 0
  for (let i = 0; i < RATE_WINDOW_SECS; i++) {
    const sec = job.rateRing.secs[i] ?? 0
    if (sec >= cutoff && sec <= nowSec)
      totalTested += job.rateRing.tested[i] ?? 0
  }
  if (totalTested <= 0) return 0
  const createdSec = Math.floor(job.createdAt / 1000)
  const activeSecs = Math.max(
    1,
    Math.min(RATE_WINDOW_SECS, nowSec - Math.max(cutoff, createdSec) + 1)
  )
  return Math.min(MAX_PUBLIC_RATE, Math.round(totalTested / activeSecs))
}

export function sanitizeReissue(raw: unknown): SeedRange[] {
  if (!Array.isArray(raw)) return []
  return raw
    .filter(
      (r): r is SeedRange =>
        Boolean(r) &&
        typeof r === 'object' &&
        Number.isSafeInteger(r.startSeed) &&
        Number.isSafeInteger(r.endSeedExclusive) &&
        r.startSeed >= 0 &&
        r.endSeedExclusive > r.startSeed &&
        r.endSeedExclusive <= TOTAL_SEEDS
    )
    .slice(0, MAX_REISSUE_PERSIST)
}

export function countByClientHash(
  entries: Iterable<{ clientHash?: string }>,
  clientHash: string | undefined
): number {
  if (!clientHash) return 0
  let count = 0
  for (const item of entries) if (item.clientHash === clientHash) count++
  return count
}

export function reverseCredits(
  credits: Map<string, number>,
  contributor: string | undefined,
  tested: number
) {
  if (!contributor || tested <= 0) return
  const next = (credits.get(contributor) ?? 0) - tested
  if (next > 0) credits.set(contributor, next)
  else credits.delete(contributor)
}

export function mergeCredits(
  credits: Map<string, number>,
  inFlight: Map<string, number>
): Array<[string, number]> {
  const merged = new Map<string, number>(credits)
  for (const [id, tested] of inFlight)
    if (tested > 0) merged.set(id, (merged.get(id) ?? 0) + tested)
  return [...merged].filter(([, v]) => v > 0)
}

export function readPoolAttachment(
  ws: CfWebSocket
): PoolSocketAttachment | undefined {
  try {
    const raw =
      ws.deserializeAttachment() as Partial<PoolSocketAttachment> | null
    return raw && typeof raw.kind === 'string' && typeof raw.id === 'string'
      ? (raw as PoolSocketAttachment)
      : undefined
  } catch {
    return undefined
  }
}

export function sendPoolJson(
  ws: CfWebSocket | undefined,
  msg: PoolVolunteerEvent | PoolSearcherEvent
): boolean {
  return ws ? safeSend(ws, JSON.stringify(msg)) : false
}

export function parsePoolJson(
  message: string,
  maxBytes: number
): Record<string, unknown> | 'too_large' | null {
  if (Buffer.byteLength(message, 'utf8') > maxBytes) return 'too_large'
  try {
    const p = JSON.parse(message)
    return p && typeof p === 'object' ? (p as Record<string, unknown>) : null
  } catch {
    return null
  }
}
