import type { ParsedSeed } from '../src/engine/types'
import { recordMatchSample } from './pool-graduation'
import type { PoolContext } from './pool-handlers'
import * as ps from './pool-state'
import { type CfWebSocket, safeClose, safeSerializeAttachment } from './types'

/** One identity per connection an IP may hold, so a full house still earns. */
export const MAX_CONTRIBUTORS_PER_IP = ps.MAX_VOLUNTEERS_PER_IP
export const IP_CREDIT_WINDOW_MS = 5 * 60_000
const MAX_IP_CREDIT_BUCKETS = 512

/**
 * Caps how many contributor identities one IP can earn credit for at a time.
 * The lobby already caps credit per identity, so without this a single machine
 * could reconnect under new identities to fill the leaderboard.
 */
export class PoolIpCreditGuard {
  /** IP -> contributor -> last credited at. */
  private readonly entries = new Map<string, Map<string, number>>()

  allow(
    clientHash: string | undefined,
    contributor: string | undefined,
    now: number
  ): boolean {
    if (!contributor) return false
    if (!clientHash) return true
    let seen = this.entries.get(clientHash)
    if (!seen) {
      if (this.entries.size >= MAX_IP_CREDIT_BUCKETS) {
        const oldest = this.entries.keys().next().value
        if (oldest !== undefined) this.entries.delete(oldest)
      }
      seen = new Map()
    }
    for (const [id, at] of seen)
      if (now - at >= IP_CREDIT_WINDOW_MS) seen.delete(id)
    if (!seen.has(contributor) && seen.size >= MAX_CONTRIBUTORS_PER_IP)
      return false
    seen.set(contributor, now)
    // Refresh insertion order so eviction drops the least recently credited IP.
    this.entries.delete(clientHash)
    this.entries.set(clientHash, seen)
    return true
  }
}

/**
 * Quarantine a contributor + IP and immediately sweep ALL live volunteer
 * sockets sharing either identity, stripping pending credits and leases.
 */
export function quarantineParty(
  ctx: PoolContext,
  contributor: string | undefined,
  clientHash: string | undefined,
  now: number,
  message = 'Verification check failed',
  reason = 'Quarantined',
  accusedVolId?: string
) {
  ctx.guards.quarantine(contributor, clientHash, now)
  if (contributor) ctx.credits.delete(contributor)
  const victims: Array<[CfWebSocket, ps.VolunteerAttachment]> = []
  for (const [ws, vol] of ctx.volunteers) {
    const matchId = accusedVolId !== undefined && vol.id === accusedVolId
    const matchContrib =
      contributor !== undefined && vol.contributor === contributor
    const matchIp = clientHash !== undefined && vol.clientHash === clientHash
    if (!matchId && !matchContrib && !matchIp) continue
    // Mark them all first: evicting one redispatches idle volunteers.
    vol.quarantined = true
    victims.push([ws, vol])
  }
  for (const [badWs, badVol] of victims) {
    if (badVol.contributor) ctx.credits.delete(badVol.contributor)
    badVol.credit = undefined
    ctx.scheduler.releaseLease(badVol)
    safeSerializeAttachment(badWs, badVol)
    ps.sendPoolJson(badWs, { type: 'error', message })
    safeClose(badWs, 4003, reason)
    ctx.evictSocket(badWs)
  }
}

export function evictJobWithError(
  ctx: PoolContext,
  job: ps.PoolJob,
  message: string,
  reason: string,
  now: number
) {
  const sWs = ctx.searcherById.get(job.searcherId)
  const s = sWs ? ctx.searchers.get(sWs) : undefined
  if (sWs && s) {
    s.jobId = undefined
    safeSerializeAttachment(sWs, s)
    ps.sendPoolJson(sWs, { type: 'error', message })
    ctx.searchers.delete(sWs)
    ctx.searcherById.delete(s.id)
    safeClose(sWs, 4003, reason)
  }
  ctx.cancelJob(job.jobId, now)
}

export function recordPoolJobStrike(
  job: ps.PoolJob | undefined,
  volId: string,
  clientHash: string | undefined,
  kind: 'failed' | 'timeout'
) {
  if (!job) return { job: undefined, evict: false }
  const proven = job.tested > 0 || job.completedPackets > 0
  // A timeout on a working job is the device's fault (sleep, slow network).
  // Excluding it would leave it idle for the rest of its session.
  if (
    !(proven && kind === 'timeout') &&
    job.excludedVolunteers.size < ps.MAX_VOLUNTEERS
  )
    job.excludedVolunteers.add(volId)
  if (proven) return { job, evict: false }
  const set = kind === 'failed' ? job.failedVolunteers : job.timedOutVolunteers
  set.add(clientHash ? `ip:${clientHash}` : volId)
  return { job, evict: set.size >= ps.MAX_JOB_FAILED_VOLUNTEERS }
}

export function handlePoolJobTimeout(
  ctx: PoolContext,
  jobId: string,
  vol: ps.VolunteerAttachment,
  now: number
): boolean {
  const { job, evict } = ctx.scheduler.recordJobTimeout(
    jobId,
    vol.id,
    vol.clientHash
  )
  if (evict && job)
    evictJobWithError(
      ctx,
      job,
      'Query timed out on multiple volunteers and was removed',
      'Job timed out',
      now
    )
  return evict
}

export function forwardPoolBatch(
  ctx: PoolContext,
  vol: ps.VolunteerAttachment,
  job: ps.PoolJob,
  done: { leaseId: number; from: number; to: number; matches: ParsedSeed[] },
  res: ps.LeaseOutcome,
  now: number
) {
  const forwardMatches =
    res.spotCheck && res.expectedSeed !== undefined
      ? done.matches.filter((m) => m.value !== res.expectedSeed)
      : done.matches
  const shouldForward =
    (!res.spotCheck && !res.audit) || forwardMatches.length > 0
  if (forwardMatches.length > 0) {
    ctx.guards.recordReceipt(done.leaseId, {
      volId: vol.id,
      contributor: vol.contributor,
      clientHash: vol.clientHash,
      jobId: job.jobId,
      startSeed: done.from,
      endSeedExclusive: done.to,
      matchCount: forwardMatches.length,
      tested: res.spotCheck || res.audit ? 0 : res.tested,
      computeMs: res.spotCheck || res.audit ? 0 : (res.computeMs ?? 0),
      at: now,
      expiresAt: now + ps.LEASE_RECEIPT_TTL_MS,
    })
    recordMatchSample(job, done.leaseId, vol, forwardMatches.length, now)
  }
  const searcherWs = shouldForward
    ? ctx.searcherById.get(job.searcherId)
    : undefined
  if (
    searcherWs &&
    !ps.sendPoolJson(searcherWs, {
      type: 'batch',
      jobId: job.jobId,
      leaseId: done.leaseId,
      tested: res.spotCheck || res.audit ? 0 : res.tested,
      matches: forwardMatches,
      helpers: job.activeLeases + 1,
      rate: ps.jobRate(job, now),
    })
  )
    ctx.evictSocket(searcherWs)
}
