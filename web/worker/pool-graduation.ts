import { MAX_PACKET_MATCHES } from '../src/features/environments/pool-protocol'
import { verifierKey } from './pool-spotcheck'
import type * as ps from './pool-state'
import { uint, validLeaseId, validRejector } from './pool-validation'

export const SERVER_MIN_MS_PER_MATCH = 2 * 60_000
export const MAX_POOL_JOB_MATCHES = 10
export const MATCH_SETTLE_MS = 10_000
const MIN_GRADUATE_MATCHES = 3
const MIN_GRADUATE_PARTIES = 2
const MAX_MATCH_SAMPLES = 64

export interface MatchSample {
  leaseId: number
  party: string
  count: number
  at: number
}

export function recordMatchSample(
  job: ps.PoolJob,
  leaseId: number,
  vol: ps.VolunteerAttachment,
  count: number,
  now: number
) {
  if (count <= 0) return
  job.matchSamples.push({
    leaseId,
    party: verifierKey(vol.id, vol.clientHash),
    count,
    at: now,
  })
  while (job.matchSamples.length > MAX_MATCH_SAMPLES) job.matchSamples.shift()
}

export function sanitizeMatchSamples(raw: unknown, now: number): MatchSample[] {
  if (!Array.isArray(raw)) return []
  const out: MatchSample[] = []
  for (const r of raw.slice(-MAX_MATCH_SAMPLES)) {
    if (!r || typeof r !== 'object' || Array.isArray(r)) continue
    const s = r as MatchSample
    if (
      !validLeaseId(s.leaseId) ||
      typeof s.party !== 'string' ||
      (!validRejector(s.party) && !/^v:[a-zA-Z0-9_-]{1,64}$/.test(s.party)) ||
      !uint(s.count, MAX_PACKET_MATCHES) ||
      !s.count ||
      !uint(s.at, now + 10_000)
    )
      continue
    out.push({ leaseId: s.leaseId, party: s.party, count: s.count, at: s.at })
  }
  return out
}

/** Graduate easy/abundant jobs empirically without trusting client probability. */
export function shouldGraduateJob(job: ps.PoolJob, now: number): string | null {
  let settled = 0
  let total = 0
  let capped = 0
  const parties = new Set<string>()
  const allParties = new Set<string>()
  for (const s of job.matchSamples) {
    total += s.count
    allParties.add(s.party)
    if (s.count >= MAX_PACKET_MATCHES) capped++
    if (now - s.at < MATCH_SETTLE_MS) continue
    settled += s.count
    parties.add(s.party)
  }
  // Evict 100%-match flood queries immediately once 2 independent parties see
  // capped/massive match batches instead of waiting out MATCH_SETTLE_MS.
  if (
    allParties.size >= MIN_GRADUATE_PARTIES &&
    (capped >= 2 || total >= MAX_PACKET_MATCHES * 2)
  )
    return 'Query matches too frequently for pool'
  if (parties.size < MIN_GRADUATE_PARTIES) return null
  if (settled >= MAX_POOL_JOB_MATCHES) return 'Pool match cap reached'
  if (
    settled >= MIN_GRADUATE_MATCHES &&
    job.actualComputeMs / settled < SERVER_MIN_MS_PER_MATCH
  )
    return 'Query finds matches fast enough locally'
  return null
}
