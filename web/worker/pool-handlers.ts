import { digest } from '../scripts/cluster/hub-state'
import {
  POOL_VERSION,
  validPoolDone,
} from '../src/features/environments/pool-protocol'
import { validCount, validPeerId } from '../src/features/environments/protocol'
import type { PoolGuards } from './pool-canaries'
import { recordMatchSample } from './pool-graduation'
import type { PoolScheduler } from './pool-scheduler'
import {
  graduateJobIfReady,
  handlePoolSubmit,
  rejectClose,
} from './pool-searcher'
import type { SpotCheckDispute } from './pool-spotcheck'
import * as ps from './pool-state'
import { creditVolunteer } from './pool-wake'
import { type CfWebSocket, safeClose, safeSerializeAttachment } from './types'

export { handlePoolSearcherMessage } from './pool-searcher'

const MAX_FAILURES_PER_WINDOW = 10

export interface PoolContext {
  readonly scheduler: PoolScheduler
  readonly guards: PoolGuards
  readonly volunteers: Map<CfWebSocket, ps.VolunteerAttachment>
  readonly searchers: Map<CfWebSocket, ps.SearcherAttachment>
  readonly searcherById: Map<string, CfWebSocket>
  readonly knownJobs: WeakMap<CfWebSocket, Set<string>>
  readonly credits: Map<string, number>
  readonly engine: string
  readonly nativeEngine: string
  getPowSecret(): Promise<string>
  persistJobs(): Promise<void>
  persistCredits(): Promise<void>
  maybePersistJobs(now: number): Promise<void>
  needsAsyncMaintenance(now: number): boolean
  refreshAlarm(now: number): Promise<void>
  flushCredits(now: number, force?: boolean): Promise<void>
  cancelJob(jobId: string, now: number): void
  dispatchOne(
    ws: CfWebSocket,
    vol: ps.VolunteerAttachment,
    now: number,
    dirty?: boolean
  ): void
  dispatchIdle(now: number): void
  evictSocket(ws: CfWebSocket): void
}

function quarantineAccused(
  ctx: PoolContext,
  accused: SpotCheckDispute,
  now: number
) {
  ctx.guards.quarantine(
    accused.accusedContributor,
    accused.accusedClientHash,
    now
  )
  if (accused.accusedContributor) ctx.credits.delete(accused.accusedContributor)
  for (const [badWs, badVol] of [...ctx.volunteers]) {
    if (badVol.id !== accused.accusedVolId) continue
    badVol.quarantined = true
    badVol.credit = undefined
    ctx.scheduler.releaseLease(badVol)
    safeSerializeAttachment(badWs, badVol)
    rejectClose(badWs, 4003, 'Verification check failed', 'Quarantined')
    ctx.evictSocket(badWs)
  }
}

export async function handlePoolHandshake(
  ctx: PoolContext,
  ws: CfWebSocket,
  msg: Record<string, unknown>,
  now: number
) {
  const pending = ps.readPoolAttachment(ws)
  if (
    pending?.kind !== 'pending' ||
    (msg.id !== undefined && !validPeerId(msg.id)) ||
    (msg.clientId !== undefined && !validPeerId(msg.clientId)) ||
    (msg.volunteerId !== undefined && !validPeerId(msg.volunteerId))
  )
    return safeClose(ws, 4001, 'Invalid session')
  const { id, clientHash } = pending
  if (msg.type === 'submit')
    return handlePoolSubmit(ctx, ws, id, clientHash, msg, now)
  if (msg.type !== 'volunteer') return safeClose(ws, 4001, 'Invalid handshake')
  const ok =
    msg.version === POOL_VERSION &&
    (msg.engine === ctx.engine || msg.nativeEngine === ctx.nativeEngine)
  if (!ok) return safeClose(ws, 4004, 'Engine or protocol mismatch')
  const { cores, hasGpu, proof } = msg
  if (
    typeof cores !== 'number' ||
    !validCount(cores) ||
    (hasGpu !== undefined && typeof hasGpu !== 'boolean') ||
    (proof !== undefined &&
      (typeof proof !== 'string' || !/^[0-9a-f]{64}$/.test(proof)))
  )
    return safeClose(ws, 4001, 'Invalid volunteer')
  const contributor = proof
    ? digest(proof).toString('hex').slice(0, 16)
    : undefined
  if (ctx.guards.isQuarantined(contributor, clientHash, now))
    return rejectClose(
      ws,
      4003,
      'Volunteer temporarily quarantined',
      'Quarantined'
    )
  if (ctx.volunteers.size >= ps.MAX_VOLUNTEERS)
    return rejectClose(ws, 4003, 'Volunteer pool full')
  if (
    ps.countByClientHash(ctx.volunteers.values(), clientHash) >=
    ps.MAX_VOLUNTEERS_PER_IP
  )
    return rejectClose(
      ws,
      4003,
      'Too many volunteers from this network',
      'Too many volunteers'
    )
  if (ws.readyState !== 1) return
  const vol: ps.VolunteerAttachment = {
    kind: 'volunteer',
    id,
    cores: Math.min(cores, 256),
    hasGpu: hasGpu ?? false,
    contributor,
    clientHash,
    rate: 0,
    canariesPassed: 0,
    packetsDone: 0,
  }
  ctx.volunteers.set(ws, vol)
  const sent = ps.sendPoolJson(ws, {
    type: 'welcome',
    id,
    volunteers: ctx.volunteers.size,
    searches: ctx.scheduler.jobs.size,
    packetMs: ps.targetPacketMs(ctx.volunteers.size),
  })
  if (!sent) return ctx.evictSocket(ws)
  ctx.dispatchOne(ws, vol, now, true)
}

export async function handlePoolVolunteerMessage(
  ctx: PoolContext,
  ws: CfWebSocket,
  vol: ps.VolunteerAttachment,
  msg: Record<string, unknown>,
  now: number
) {
  if (msg.type === 'failed') {
    if (
      !vol.lease ||
      typeof msg.jobId !== 'string' ||
      typeof msg.leaseId !== 'number' ||
      msg.jobId !== vol.lease.jobId ||
      msg.leaseId !== vol.lease.leaseId
    )
      return
    const { canary, spotCheck, auditOf, jobId } = vol.lease
    const failedJobId = canary || spotCheck || auditOf ? undefined : jobId
    if (!canary) ctx.knownJobs.get(ws)?.delete(jobId)
    ctx.scheduler.releaseLease(vol)
    if (ctx.guards.recordFailure(ws, now) > MAX_FAILURES_PER_WINDOW) {
      safeSerializeAttachment(ws, vol)
      safeClose(ws, 4003, 'Too many failed packets')
      return ctx.evictSocket(ws)
    }
    if (failedJobId) {
      const { job, evict } = ctx.scheduler.recordJobFailure(
        failedJobId,
        vol.id,
        vol.clientHash
      )
      if (evict && job) {
        const sWs = ctx.searcherById.get(job.searcherId)
        const s = sWs ? ctx.searchers.get(sWs) : undefined
        if (sWs && s) {
          s.jobId = undefined
          safeSerializeAttachment(sWs, s)
          ps.sendPoolJson(sWs, {
            type: 'error',
            message: 'Query failed on multiple volunteers and was removed',
          })
          ctx.searchers.delete(sWs)
          ctx.searcherById.delete(s.id)
          safeClose(sWs, 4003, 'Job evicted')
        }
        ctx.cancelJob(failedJobId, now)
        await ctx.persistJobs()
      }
    }
    if (ctx.volunteers.has(ws) && ws.readyState === 1)
      ctx.dispatchOne(ws, vol, now, true)
    return
  }
  const done = validPoolDone(msg)
  if (!done) {
    safeClose(ws, 4001, 'Invalid done payload')
    return ctx.evictSocket(ws)
  }
  const hadLease = Boolean(vol.lease)
  const res = ctx.scheduler.completeLease(vol, done, now)
  if (res.quarantine) {
    ctx.guards.quarantine(vol.contributor, vol.clientHash, now)
    if (vol.contributor) ctx.credits.delete(vol.contributor)
    vol.credit = undefined
    safeSerializeAttachment(ws, vol)
    rejectClose(ws, 4003, 'Verification check failed', 'Quarantined')
    ctx.evictSocket(ws)
    await ctx.persistJobs()
    return
  }
  if (!res.ok) {
    if (
      res.subMinPartial &&
      ctx.guards.recordFailure(ws, now) > MAX_FAILURES_PER_WINDOW
    ) {
      safeSerializeAttachment(ws, vol)
      safeClose(ws, 4003, 'Too many failed packets')
      return ctx.evictSocket(ws)
    }
    if (hadLease && !vol.lease && ctx.volunteers.has(ws) && ws.readyState === 1)
      ctx.dispatchOne(ws, vol, now, true)
    return
  }
  if (!res.canary && res.job) {
    const selfDealing = Boolean(
      vol.clientHash &&
        res.job.clientHash &&
        vol.clientHash === res.job.clientHash
    )
    if (!res.creditBlocked && !selfDealing)
      creditVolunteer(ctx, vol, res.tested)
    if (res.quarantineAccused) {
      quarantineAccused(ctx, res.quarantineAccused, now)
      await ctx.persistJobs()
    }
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
        jobId: res.job.jobId,
        startSeed: done.from,
        endSeedExclusive: done.to,
        matchCount: forwardMatches.length,
        tested: res.spotCheck || res.audit ? 0 : res.tested,
        computeMs: res.spotCheck || res.audit ? 0 : (res.computeMs ?? 0),
        at: now,
        expiresAt: now + ps.LEASE_RECEIPT_TTL_MS,
      })
      recordMatchSample(res.job, done.leaseId, vol, forwardMatches.length, now)
    }
    const searcherWs = shouldForward
      ? ctx.searcherById.get(res.job.searcherId)
      : undefined
    if (
      searcherWs &&
      !ps.sendPoolJson(searcherWs, {
        type: 'batch',
        jobId: res.job.jobId,
        leaseId: done.leaseId,
        tested: res.spotCheck || res.audit ? 0 : res.tested,
        matches: forwardMatches,
        helpers: res.job.activeLeases + 1,
        rate: ps.jobRate(res.job, now),
      })
    )
      ctx.evictSocket(searcherWs)
    const graduated = await graduateJobIfReady(ctx, res.job, now)
    if (!graduated && ctx.needsAsyncMaintenance(now)) {
      safeSerializeAttachment(ws, vol)
      try {
        await ctx.flushCredits(now)
        await ctx.maybePersistJobs(now)
      } catch {
        // Continue dispatching even on transient flush/persist failure.
      }
    }
  }
  if (ctx.volunteers.has(ws) && ws.readyState === 1)
    ctx.dispatchOne(ws, vol, now, true)
}
