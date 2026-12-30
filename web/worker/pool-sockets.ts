import { randomUUID } from 'node:crypto'
import type { PoolContext } from './pool-handlers'
import * as ps from './pool-state'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeClose,
  safeSerializeAttachment,
  upgradeResponse,
} from './types'

const MAX_PENDING = 32

export async function acceptPoolUpgrade(
  ctx: DurableObjectState,
  activeCount: number,
  request: Request,
  refreshAlarm: (now: number) => Promise<void>
): Promise<Response> {
  if (!globalThis.WebSocketPair)
    return new Response('WebSocketPair unavailable', { status: 500 })
  if (ctx.getWebSockets().length - activeCount >= MAX_PENDING)
    return new Response('Too many pending connections', { status: 429 })
  const [client, server] = Object.values(new globalThis.WebSocketPair()) as [
    CfWebSocket,
    CfWebSocket,
  ]
  const rawHash = request.headers.get('x-client-hash')
  const clientHash =
    rawHash && /^[0-9a-f]{16}$/.test(rawHash) ? rawHash : undefined
  const now = Date.now()
  ctx.acceptWebSocket(server)
  safeSerializeAttachment(server, {
    kind: 'pending',
    id: randomUUID(),
    connectedAt: now,
    ...(clientHash ? { clientHash } : {}),
  } satisfies ps.PoolSocketAttachment)
  await refreshAlarm(now)
  return upgradeResponse(client)
}

export function evictPoolSocket(ctx: PoolContext, ws: CfWebSocket) {
  const now = Date.now()
  const vol = ctx.volunteers.get(ws)
  if (vol) {
    ctx.scheduler.releaseLease(vol)
    ctx.volunteers.delete(ws)
    safeSerializeAttachment(ws, vol)
    if (ws.readyState === 1) safeClose(ws, 1011, 'Socket evicted')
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
  const vol = ctx.volunteers.get(ws)
  if (vol) {
    ctx.scheduler.releaseLease(vol)
    ctx.volunteers.delete(ws)
    return ctx.dispatchIdle(now)
  }
  const s = ctx.searchers.get(ws)
  if (!s) return
  ctx.searchers.delete(ws)
  ctx.searcherById.delete(s.id)
  if (!s.jobId) return
  ctx.cancelJob(s.jobId, now)
  await ctx.persistJobs()
}
