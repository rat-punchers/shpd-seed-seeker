import { verifierKey } from './pool-spotcheck'
import type * as ps from './pool-state'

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

/** Graduate easy/abundant jobs empirically without trusting client probability. */
export function shouldGraduateJob(job: ps.PoolJob, now: number): string | null {
  let settled = 0
  const parties = new Set<string>()
  for (const s of job.matchSamples) {
    if (now - s.at < MATCH_SETTLE_MS) continue
    settled += s.count
    parties.add(s.party)
  }
  if (parties.size < MIN_GRADUATE_PARTIES) return null
  if (settled >= MAX_POOL_JOB_MATCHES) return 'Pool match cap reached'
  if (
    settled >= MIN_GRADUATE_MATCHES &&
    job.actualComputeMs / settled < SERVER_MIN_MS_PER_MATCH
  )
    return 'Query finds matches fast enough locally'
  return null
}
