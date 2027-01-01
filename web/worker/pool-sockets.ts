import { randomUUID } from 'node:crypto'
import { validPeerId } from '../src/features/environments/protocol'
import type { PoolContext } from './pool-handlers'
import * as ps from './pool-state'
import { validHash, validLeaseId } from './pool-validation'
import { adoptClosedVolunteer, settleVolunteer } from './pool-wake'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeClose,
  safeSend,
  safeSerializeAttachment,
  upgradeResponse,
} from './types'

const MAX_PENDING = 32
const MAX_PENDING_PER_IP = 8
const MAX_CONSECUTIVE_TIMEOUTS = 2
const MAX_FRAMES_PER_WINDOW = 128
const WINDOW_MS = 10_000

// Invalid JSON/binary frames close immediately. Count even ignored messages
// (stale lease IDs, unsolicited pongs, etc.) before parsing a payload.
export class PoolFrameBudget {
  private readonly windows = new WeakMap<
    CfWebSocket,
    { until: number; count: number }
  >()

  read(
    ctx: PoolContext,
    ws: CfWebSocket,
    message: string | ArrayBuffer,
    now: number
  ) {
    const close = (reason: string) => {
      safeClose(ws, 4001, reason)
      ctx.evictSocket(ws)
      return undefined
    }
    let window = this.windows.get(ws)
    if (!window || now >= window.until) {
      window = { until: now + WINDOW_MS, count: 0 }
      this.windows.set(ws, window)
    }
    if (++window.count > MAX_FRAMES_PER_WINDOW)
      return close('Too many messages')
    if (typeof message !== 'string') return close('Invalid message')
    if (message === 'ping' || message === 'pong') {
      if (!ctx.volunteers.has(ws) && !ctx.searchers.has(ws))
        return close('Handshake required')
      if (message === 'ping' && !safeSend(ws, 'pong')) ctx.evictSocket(ws)
      return
    }
    const msg = ps.parsePoolJson(message)
    if (msg === 'too_large') return close('Frame too large')
    if (!msg || typeof msg.type !== 'string') return close('Invalid JSON')
    if (ctx.searchers.has(ws)) {
      if (
        !validPeerId(msg.jobId) ||
        (msg.type !== 'withdraw' &&
          (msg.type !== 'reject' || !validLeaseId(msg.leaseId)))
      )
        return close('Invalid search message')
    } else if (
      ctx.volunteers.has(ws) &&
      msg.type === 'failed' &&
      (!validPeerId(msg.jobId) || !validLeaseId(msg.leaseId))
    )
      return close('Invalid lease')
    return msg
  }
}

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
  now: number
): boolean {
  let dropped = false
  for (const [ws, vol] of [...volunteers]) {
    if (!vol.lease || now < vol.lease.expiresAt) continue
    releaseLease(vol)
    vol.consecutiveTimeouts = (vol.consecutiveTimeouts ?? 0) + 1
    if (vol.consecutiveTimeouts >= MAX_CONSECUTIVE_TIMEOUTS) {
      vol.credit = undefined
      safeSerializeAttachment(ws, vol)
      safeClose(ws, 4003, 'Volunteer unresponsive')
      volunteers.delete(ws)
      dropped = true
    } else dispatchOne(ws, vol, now, true)
  }
  return dropped
}
