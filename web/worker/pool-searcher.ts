import { randomBytes } from 'node:crypto'
import {
  extractPowSalt,
  verifyPow,
} from '../src/features/environments/pool-pow'
import {
  POOL_VERSION,
  validatePoolQuery,
} from '../src/features/environments/pool-protocol'
import type { PoolContext } from './pool-handlers'
import { purgeLeaseSpotChecks, verifierKey } from './pool-spotcheck'
import * as ps from './pool-state'
import { type CfWebSocket, safeClose, safeSerializeAttachment } from './types'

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

function detachSearcherClean(
  ctx: PoolContext,
  job: ps.PoolJob,
  reason: string
) {
  const sWs = ctx.searcherById.get(job.searcherId)
  const s = sWs ? ctx.searchers.get(sWs) : undefined
  if (!sWs || !s) return
  s.jobId = undefined
  safeSerializeAttachment(sWs, s)
  ctx.searchers.delete(sWs)
  ctx.searcherById.delete(s.id)
  safeClose(sWs, 1000, reason)
}

export async function graduateJobIfReady(
  ctx: PoolContext,
  job: ps.PoolJob,
  now: number
): Promise<boolean> {
  const reason = shouldGraduateJob(job, now)
  if (!reason) return false
  detachSearcherClean(ctx, job, reason)
  ctx.cancelJob(job.jobId, now)
  await ctx.persistJobs()
  return true
}

function rejectClose(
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
  for (const entry of volunteers) if (entry[1].id === volId) return entry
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
  const challenge = String(msg.challenge ?? '')
  const nonce = String(msg.nonce ?? '')
  const saltInfo = extractPowSalt(challenge)
  if (!saltInfo || ctx.guards.isSaltSpent(saltInfo.salt, now))
    return rejectClose(ws, 4003, 'Invalid or replayed PoW', 'Invalid PoW')
  const secret = await ctx.getPowSecret()
  if (ws.readyState !== 1) return
  const ok = await verifyPow(challenge, nonce, secret, now)
  if (ws.readyState !== 1) return
  const bad = !ok || ctx.guards.isSaltSpent(saltInfo.salt, now)
  if (bad) return rejectClose(ws, 4003, 'Invalid or expired PoW', 'Invalid PoW')
  const queryErr = validatePoolQuery(msg.queryJson)
  if (queryErr) return rejectClose(ws, 4001, queryErr)
  const activeByIp = [...ctx.searchers.values()].filter(
    (s) => s.jobId && clientHash && s.clientHash === clientHash
  ).length
  if (activeByIp >= ps.MAX_JOBS_PER_IP)
    return rejectClose(ws, 4003, 'Too many active searches from this network')
  ctx.guards.consumeSalt(saltInfo.salt, saltInfo.expiresAt, now)
  const jobId = randomBytes(8).toString('hex')
  const startSeed =
    typeof msg.startSeed === 'number' && Number.isSafeInteger(msg.startSeed)
      ? msg.startSeed
      : 0
  const added = ctx.scheduler.addJob(
    jobId,
    id,
    msg.queryJson as string,
    startSeed,
    undefined,
    now,
    clientHash
  )
  if (!added)
    return rejectClose(ws, 4003, 'Pool is busy, try again soon', 'Pool full')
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
      detachSearcherClean(ctx, job, gradReason)
      ctx.cancelJob(job.jobId, now)
      continue
    }
    if (now - job.createdAt < ps.MAX_JOB_TTL_MS) continue
    expiredJob = true
    const sWs = ctx.searcherById.get(job.searcherId)
    const s = sWs ? ctx.searchers.get(sWs) : undefined
    if (sWs && s) {
      s.jobId = undefined
      safeSerializeAttachment(sWs, s)
      ps.sendPoolJson(sWs, {
        type: 'error',
        message: 'Search expired after maximum duration',
      })
      ctx.searchers.delete(sWs)
      ctx.searcherById.delete(s.id)
      safeClose(sWs, 4003, 'Search expired')
    }
    ctx.cancelJob(job.jobId, now)
  }
  return expiredJob
}

export async function handlePoolSearcherMessage(
  ctx: PoolContext,
  ws: CfWebSocket,
  searcher: ps.SearcherAttachment,
  msg: Record<string, unknown>,
  now: number
) {
  if (msg.type === 'withdraw' && searcher.jobId) {
    const jobId = searcher.jobId
    searcher.jobId = undefined
    ctx.searchers.delete(ws)
    ctx.searcherById.delete(searcher.id)
    safeSerializeAttachment(ws, searcher)
    safeClose(ws, 1000, 'Withdrawn')
    ctx.cancelJob(jobId, now)
    await ctx.persistJobs()
    return
  }
  if (
    msg.type !== 'reject' ||
    typeof msg.leaseId !== 'number' ||
    !Number.isSafeInteger(msg.leaseId) ||
    !searcher.jobId ||
    (msg.jobId !== undefined && msg.jobId !== searcher.jobId)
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
  if (strikeCount >= 2) {
    ctx.guards.quarantine(rec.contributor, rec.clientHash, now)
    if (rec.contributor) ctx.credits.delete(rec.contributor)
    if (live) {
      const [badWs, badVol] = live
      badVol.rejectStrikes = strikeCount
      badVol.quarantined = true
      ctx.scheduler.releaseLease(badVol)
      safeSerializeAttachment(badWs, badVol)
      safeClose(badWs, 4003, 'Unverified match reported')
      ctx.evictSocket(badWs)
    }
  } else if (live) {
    const [badWs, badVol] = live
    badVol.rejectStrikes = strikeCount
    badVol.forceCanary = true
    const hashes = new Set(badVol.rejectorHashes ?? [])
    hashes.add(rejectorKey)
    badVol.rejectorHashes = [...hashes]
    safeSerializeAttachment(badWs, badVol)
  }
  await ctx.persistJobs()
  ctx.dispatchIdle(now)
}
