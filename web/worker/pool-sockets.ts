import { randomUUID } from 'node:crypto'
import { sweepExpiredPending } from './pool-canaries'
import type { PoolContext } from './pool-handlers'
import { handlePoolJobTimeout } from './pool-quarantine'
import { expireStaleJobs } from './pool-searcher'
import * as ps from './pool-state'
import { validHash } from './pool-validation'
import { adoptClosedVolunteer, settleVolunteer } from './pool-wake'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeClose,
  safeSerializeAttachment,
  upgradeResponse,
  type WorkerEnv,
} from './types'

const MAX_PENDING = 32
const MAX_PENDING_PER_IP = 8
const MAX_CONSECUTIVE_TIMEOUTS = 2

export async function acceptPoolUpgrade(
  ctx: DurableObjectState,
  request: Request,
  refreshAlarm: (now: number) => Promise<void>
): Promise<Response> {
  if (!globalThis.WebSocketPair)
    return new Response('WebSocketPair unavailable', { status: 500 })
  const rawHash = request.headers.get('x-client-hash')
  const clientHash = validHash(rawHash) ? rawHash : undefined
  let pending = 0
  let fromIp = 0
  for (const ws of ctx.getWebSockets()) {
    if (ws.readyState !== 1) continue
    const att = ps.readPoolAttachment(ws)
    if (att?.kind !== 'pending') continue
    pending++
    if (att.clientHash === clientHash) fromIp++
    if (pending >= MAX_PENDING || fromIp >= MAX_PENDING_PER_IP)
      return new Response('Too many pending connections', { status: 429 })
  }
  const [client, server] = Object.values(new globalThis.WebSocketPair()) as [
    CfWebSocket,
    CfWebSocket,
  ]
  const now = Date.now()
  ctx.acceptWebSocket(server)
  const attached = safeSerializeAttachment(server, {
    kind: 'pending',
    id: randomUUID(),
    connectedAt: now,
    ...(clientHash ? { clientHash } : {}),
  } satisfies ps.PoolSocketAttachment)
  if (!attached) {
    safeClose(server, 1011, 'Session unavailable')
    return new Response('Session unavailable', { status: 503 })
  }
  await refreshAlarm(now)
  return upgradeResponse(client)
}

export function evictPoolSocket(ctx: PoolContext, ws: CfWebSocket) {
  const now = Date.now()
  const vol = ctx.volunteers.get(ws)
  if (vol) {
    const owed = settleVolunteer(ctx, ws, vol)
    if (ws.readyState === 1) safeClose(ws, 1011, 'Socket evicted')
    if (owed) void ctx.persistCredits().catch(() => {})
    return ctx.dispatchIdle(now)
  }
  const s = ctx.searchers.get(ws)
  if (s) {
    ctx.searchers.delete(ws)
    ctx.searcherById.delete(s.id)
    const jobId = s.jobId
    s.jobId = undefined
    safeSerializeAttachment(ws, s)
    if (ws.readyState === 1) safeClose(ws, 1011, 'Socket evicted')
    if (jobId) {
      ctx.cancelJob(jobId, now)
      void ctx.persistJobs().catch(() => {})
    }
    return
  }
  if (ws.readyState === 1) safeClose(ws, 1011, 'Socket evicted')
}

export function dispatchPoolLease(
  ctx: PoolContext,
  ws: CfWebSocket,
  vol: ps.VolunteerAttachment,
  now: number,
  dirty = false
) {
  if (vol.lease || vol.quarantined || !ctx.volunteers.has(ws)) return
  const issued = ctx.scheduler.issueLease(vol, ctx.volunteers.size, now)
  if (!issued) {
    if (dirty) safeSerializeAttachment(ws, vol)
    if (!ps.sendPoolJson(ws, { type: 'idle', volunteers: ctx.volunteers.size }))
      ctx.evictSocket(ws)
    return
  }
  safeSerializeAttachment(ws, vol)
  let seen = ctx.knownJobs.get(ws)
  if (!seen) {
    seen = new Set()
    ctx.knownJobs.set(ws, seen)
  }
  const { lease, queryJson } = issued
  const includeQuery = lease.canary || !seen.has(lease.jobId)
  if (!lease.canary) seen.add(lease.jobId)
  const work = {
    type: 'work' as const,
    jobId: lease.jobId,
    leaseId: lease.leaseId,
    startSeed: lease.startSeed,
    endSeedExclusive: lease.endSeedExclusive,
    ...(includeQuery ? { queryJson } : {}),
  }
  if (!ps.sendPoolJson(ws, work)) ctx.evictSocket(ws)
}

export function cancelPoolJob(ctx: PoolContext, jobId: string, now: number) {
  ctx.scheduler.removeJob(jobId)
  for (const [ws, vol] of [...ctx.volunteers]) {
    ctx.knownJobs.get(ws)?.delete(jobId)
    if (vol.lease?.jobId !== jobId) continue
    vol.lease = undefined
    if (!ps.sendPoolJson(ws, { type: 'cancel', jobId })) ctx.evictSocket(ws)
    else ctx.dispatchOne(ws, vol, now, true)
  }
}

export async function handlePoolClose(ctx: PoolContext, ws: CfWebSocket) {
  const now = Date.now()
  const vol = ctx.volunteers.get(ws) ?? adoptClosedVolunteer(ctx, ws)
  if (vol) {
    const owed = settleVolunteer(ctx, ws, vol)
    ctx.dispatchIdle(now)
    return owed ? ctx.persistCredits() : undefined
  }
  const s = ctx.searchers.get(ws)
  if (!s) return
  ctx.searchers.delete(ws)
  ctx.searcherById.delete(s.id)
  if (!s.jobId) return
  ctx.cancelJob(s.jobId, now)
  await ctx.persistJobs()
}

export function sweepTimedOutVolunteers(
  volunteers: Map<CfWebSocket, ps.VolunteerAttachment>,
  releaseLease: (vol: ps.VolunteerAttachment) => void,
  dispatchOne: (
    ws: CfWebSocket,
    vol: ps.VolunteerAttachment,
    now: number,
    dirty?: boolean
  ) => void,
  now: number,
  onJobTimeout?: (jobId: string, vol: ps.VolunteerAttachment) => boolean
): boolean {
  let dropped = false
  for (const [ws, vol] of [...volunteers]) {
    if (!vol.lease || now < vol.lease.expiresAt) continue
    const lease = vol.lease
    const jobId =
      lease.canary || lease.spotCheck || lease.auditOf ? undefined : lease.jobId
    releaseLease(vol)
    const jobEvicted = jobId ? Boolean(onJobTimeout?.(jobId, vol)) : false
    if (jobEvicted) {
      dropped = true
      continue
    }
    vol.consecutiveTimeouts = (vol.consecutiveTimeouts ?? 0) + 1
    if (vol.consecutiveTimeouts >= MAX_CONSECUTIVE_TIMEOUTS) {
      vol.credit = undefined
      safeSerializeAttachment(ws, vol)
      safeClose(ws, 4000, 'Volunteer unresponsive')
      volunteers.delete(ws)
      dropped = true
    } else dispatchOne(ws, vol, now, true)
  }
  return dropped
}

export async function ensurePoolEngine(
  target: { engine: string; nativeEngine: string },
  env: WorkerEnv,
  ws: CfWebSocket
): Promise<boolean> {
  if (target.engine) return true
  const m = await ps.fetchEngineManifest(env)
  if (!m) {
    safeClose(ws, 4003, 'Pool relay unavailable')
    return false
  }
  target.engine = m.wasm
  target.nativeEngine = m.native
  return true
}

export function dispatchPoolIdle(ctx: PoolContext, now: number) {
  for (const [ws, vol] of [...ctx.volunteers])
    if (!vol.lease && !vol.quarantined) ctx.dispatchOne(ws, vol, now)
}

export function sweepPoolState(
  ctx: PoolContext,
  state: DurableObjectState,
  now: number
) {
  sweepExpiredPending(state, now, ps.PENDING_TIMEOUT_MS)
  const expired = expireStaleJobs(ctx, now)
  const dropped = sweepTimedOutVolunteers(
    ctx.volunteers,
    (v) => ctx.scheduler.releaseLease(v),
    ctx.dispatchOne,
    now,
    (jobId, vol) => handlePoolJobTimeout(ctx, jobId, vol, now)
  )
  if (dropped) ctx.dispatchIdle(now)
  return { expired, dropped }
}
