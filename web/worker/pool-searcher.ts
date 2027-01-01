import { randomBytes } from 'node:crypto'
import {
  extractPowSalt,
  verifyPow,
} from '../src/features/environments/pool-pow'
import {
  canonicalizePoolQuery,
  isValidPoolProbability,
  POOL_VERSION,
} from '../src/features/environments/pool-protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import { shouldGraduateJob } from './pool-graduation'
import type { PoolContext } from './pool-handlers'
import { purgeLeaseSpotChecks } from './pool-spotcheck'
import * as ps from './pool-state'
import { uint } from './pool-validation'
import { type CfWebSocket, safeClose, safeSerializeAttachment } from './types'

export {
  MATCH_SETTLE_MS,
  MAX_POOL_JOB_MATCHES,
  SERVER_MIN_MS_PER_MATCH,
  shouldGraduateJob,
} from './pool-graduation'

function detachSearcher(
  ctx: PoolContext,
  searcherId: string,
  code: number,
  reason: string,
  errorMessage?: string
) {
  const sWs = ctx.searcherById.get(searcherId)
  const s = sWs ? ctx.searchers.get(sWs) : undefined
  if (!sWs || !s) return
  s.jobId = undefined
  safeSerializeAttachment(sWs, s)
  if (errorMessage)
    ps.sendPoolJson(sWs, { type: 'error', message: errorMessage })
  ctx.searchers.delete(sWs)
  ctx.searcherById.delete(s.id)
  safeClose(sWs, code, reason)
}

export async function graduateJobIfReady(
  ctx: PoolContext,
  job: ps.PoolJob,
  now: number
): Promise<boolean> {
  const reason = shouldGraduateJob(job, now)
  if (!reason) return false
  detachSearcher(ctx, job.searcherId, 1000, reason)
  ctx.cancelJob(job.jobId, now)
  await ctx.persistJobs()
  return true
}

export function rejectClose(
  ws: CfWebSocket,
  code: number,
  message: string,
  reason = message
) {
  ps.sendPoolJson(ws, { type: 'error', message })
  safeClose(ws, code, reason)
}

function findVolunteerById(
  volunteers: Map<CfWebSocket, ps.VolunteerAttachment>,
  volId: string
): [CfWebSocket, ps.VolunteerAttachment] | undefined {
  for (const e of volunteers) if (e[1].id === volId) return e
  return undefined
}

export async function handlePoolSubmit(
  ctx: PoolContext,
  ws: CfWebSocket,
  id: string,
  clientHash: string | undefined,
  msg: Record<string, unknown>,
  now: number
) {
  if (msg.version !== POOL_VERSION || msg.engine !== ctx.engine)
    return safeClose(ws, 4004, 'Engine or protocol mismatch')
  const { challenge, nonce, startSeed } = msg
  if (
    typeof challenge !== 'string' ||
    challenge.length > 256 ||
    typeof nonce !== 'string' ||
    nonce.length > 64
  )
    return rejectClose(ws, 4003, 'Invalid PoW')
  const saltInfo = extractPowSalt(challenge)
  if (!saltInfo || ctx.guards.isSaltSpent(saltInfo.salt, now))
    return rejectClose(ws, 4003, 'Invalid or replayed PoW', 'Invalid PoW')
  const query = canonicalizePoolQuery(msg.queryJson)
  if (!query.ok) return rejectClose(ws, 4001, query.error)
  if (!uint(startSeed, TOTAL_SEEDS - 1))
    return rejectClose(ws, 4001, 'Invalid start seed')
  if (!isValidPoolProbability(msg.probability))
    return rejectClose(ws, 4001, 'Known query probability is required')

  const jobId = randomBytes(8).toString('hex')
  const admissionError = () => {
    const { jobs } = ctx.scheduler
    if (
      jobs.size >= ps.MAX_POOL_JOBS ||
      jobs.has(jobId) ||
      ctx.searcherById.has(id)
    )
      return 'Pool is busy, try again soon'
    if (ps.countByClientHash(jobs.values(), clientHash) >= ps.MAX_JOBS_PER_IP)
      return 'Too many active searches from this network'
  }
  const blocked = admissionError()
  if (blocked) return rejectClose(ws, 4003, blocked)
  const secret = await ctx.getPowSecret()
  if (ws.readyState !== 1) return
  const ok = await verifyPow(challenge, nonce, secret, now)
  if (ws.readyState !== 1) return
  // Other submissions may have completed while verifying. Recheck capacity,
  // spend the salt and add the job without yielding.
  const busy = admissionError()
  if (busy) return rejectClose(ws, 4003, busy)
  if (
    !ok ||
    !ctx.guards.consumeSalt(
      saltInfo.salt,
      saltInfo.expiresAt,
      Date.now(),
      clientHash
    )
  )
    return rejectClose(ws, 4003, 'Invalid or expired PoW', 'Invalid PoW')
  if (
    !ctx.scheduler.addJob(
      jobId,
      id,
      query.queryJson,
      startSeed,
      undefined,
      now,
      clientHash
    )
  )
    return rejectClose(ws, 4003, 'Pool is busy, try again soon')
  const searcher: ps.SearcherAttachment = {
    kind: 'searcher',
    id,
    jobId,
    clientHash,
  }
  ctx.searchers.set(ws, searcher)
  ctx.searcherById.set(id, ws)
  safeSerializeAttachment(ws, searcher)
  try {
    await ctx.persistJobs()
  } catch {
    ctx.searchers.delete(ws)
    ctx.searcherById.delete(id)
    ctx.scheduler.removeJob(jobId)
    return rejectClose(ws, 4003, 'Pool storage unavailable', 'Storage error')
  }
  if (ws.readyState !== 1) {
    ctx.searchers.delete(ws)
    ctx.searcherById.delete(id)
    ctx.cancelJob(jobId, now)
    return ctx.persistJobs()
  }
  if (
    !ps.sendPoolJson(ws, {
      type: 'accepted',
      jobId,
      volunteers: ctx.volunteers.size,
    })
  )
    return ctx.evictSocket(ws)
  ctx.dispatchIdle(now)
  await ctx.refreshAlarm(now)
}

export function expireStaleJobs(ctx: PoolContext, now: number): boolean {
  let expiredJob = false
  for (const job of [...ctx.scheduler.jobs.values()]) {
    const gradReason = shouldGraduateJob(job, now)
    if (gradReason) {
      expiredJob = true
      detachSearcher(ctx, job.searcherId, 1000, gradReason)
      ctx.cancelJob(job.jobId, now)
      continue
    }
    if (now - job.createdAt < ps.MAX_JOB_TTL_MS) continue
    expiredJob = true
    detachSearcher(
      ctx,
      job.searcherId,
      4003,
      'Search expired',
      'Search expired after maximum duration'
    )
    ctx.cancelJob(job.jobId, now)
  }
  return expiredJob
}

export async function handlePoolSearcherMessage(
  ctx: PoolContext,
  _ws: CfWebSocket,
  searcher: ps.SearcherAttachment,
  msg: Record<string, unknown>,
  now: number
) {
  if (!searcher.jobId || msg.jobId !== searcher.jobId) return
  if (msg.type === 'withdraw') {
    const jobId = searcher.jobId
    detachSearcher(ctx, searcher.id, 1000, 'Withdrawn')
    ctx.cancelJob(jobId, now)
    await ctx.persistJobs()
    return
  }
  if (
    msg.type !== 'reject' ||
    typeof msg.leaseId !== 'number' ||
    !Number.isSafeInteger(msg.leaseId) ||
    msg.leaseId <= 0
  )
    return
  const job = ctx.scheduler.jobs.get(searcher.jobId)
  if (!job || job.rejectCount >= ps.MAX_REJECTS_PER_JOB) return
  const rec = ctx.guards.leaseReceipts.get(msg.leaseId)
  if (
    !rec ||
    rec.jobId !== searcher.jobId ||
    rec.matchCount <= 0 ||
    rec.expiresAt <= now
  )
    return
  job.rejectCount++
  ctx.guards.leaseReceipts.delete(msg.leaseId)
  purgeLeaseSpotChecks(job, msg.leaseId)
  job.matchSamples = job.matchSamples.filter((s) => s.leaseId !== msg.leaseId)
  ctx.scheduler.requeueRange(
    rec.jobId,
    rec.startSeed,
    rec.endSeedExclusive,
    rec.matchCount,
    rec.tested,
    rec.computeMs,
    rec.volId
  )
  ps.reverseCredits(ctx.credits, rec.contributor, rec.tested)
  const rejectorKey = searcher.clientHash
    ? `ip:${searcher.clientHash}`
    : `s:${searcher.id}`
  const strikeCount = ctx.guards.recordRejector(rec.volId, rejectorKey)
  const live = findVolunteerById(ctx.volunteers, rec.volId)
  if (live?.[1].credit)
    live[1].credit = Math.max(0, live[1].credit - rec.tested)
  if (strikeCount >= 2) {
    ctx.guards.quarantine(rec.contributor, rec.clientHash, now)
    if (rec.contributor) ctx.credits.delete(rec.contributor)
    if (live) {
      const [badWs, badVol] = live
      badVol.rejectStrikes = strikeCount
      badVol.quarantined = true
      badVol.credit = undefined
      ctx.scheduler.releaseLease(badVol)
      safeSerializeAttachment(badWs, badVol)
      safeClose(badWs, 4003, 'Unverified match reported')
      ctx.evictSocket(badWs)
    }
  } else if (live) {
    const [badWs, badVol] = live
    badVol.rejectStrikes = strikeCount
    badVol.forceCanary = true
    badVol.rejectorHashes = [
      ...new Set([...(badVol.rejectorHashes ?? []), rejectorKey]),
    ].slice(0, ps.MAX_REJECTOR_HASHES)
    safeSerializeAttachment(badWs, badVol)
  }
  await ctx.persistJobs()
  ctx.dispatchIdle(now)
}
