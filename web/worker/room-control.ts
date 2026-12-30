import { randomUUID } from 'node:crypto'
import { Hub } from '../scripts/cluster/hub'
import {
  MAX_FRAME_BYTES,
  validRoom,
} from '../src/features/environments/protocol'
import * as h from './room-helpers'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeClose,
  safeSerializeAttachment,
  upgradeResponse,
} from './types'

export const CONTROL_LIMIT = 30
export const CONTROL_WINDOW_MS = 60_000

const CONTROL_TYPES = new Set(['configure', 'community', 'forget'])

export function readClientHash(request: Request): string | undefined {
  const raw = request.headers.get('x-client-hash')
  return raw && raw.length > 0 && raw.length <= 128 ? raw : undefined
}

export function parseRoomInit(request: Request, body: unknown) {
  const b =
    body && typeof body === 'object' ? (body as Record<string, unknown>) : null
  if (!b || !validRoom(b.room) || typeof b.engine !== 'string' || !b.engine)
    return null
  const nativeEngine =
    typeof b.nativeEngine === 'string' && b.nativeEngine
      ? b.nativeEngine
      : undefined
  const rawOwner =
    readClientHash(request) ??
    (typeof b.ownerHash === 'string' &&
    b.ownerHash.length > 0 &&
    b.ownerHash.length <= 128
      ? b.ownerHash
      : undefined)
  return { room: b.room, engine: b.engine, nativeEngine, ownerHash: rawOwner }
}

export function acceptPendingSocket(
  ctx: DurableObjectState,
  request: Request,
  sockets: Map<CfWebSocket, h.LiveSocket>,
  maxPending: number,
  onClose: (ws: CfWebSocket) => void
): { response: Response; now?: number } {
  let pending = 0
  for (const s of sockets.values())
    if (s.attachment.kind === 'pending') pending++
  if (pending >= maxPending)
    return {
      response: new Response('Too many pending connections', { status: 429 }),
    }
  if (!globalThis.WebSocketPair)
    return {
      response: new Response('WebSocketPair unavailable', { status: 500 }),
    }
  const [client, server] = Object.values(new globalThis.WebSocketPair()) as [
    CfWebSocket,
    CfWebSocket,
  ]
  const now = Date.now()
  const clientHash = readClientHash(request)
  const attachment: h.RoomSocketAttachment = {
    connId: randomUUID(),
    kind: 'pending',
    connectedAt: now,
    ...(clientHash ? { clientHash } : {}),
  }
  ctx.acceptWebSocket(server)
  safeSerializeAttachment(server, attachment)
  sockets.set(server, {
    ws: server,
    adapter: h.makeAdapter(server, onClose),
    attachment,
    last: now,
  })
  return { response: upgradeResponse(client), now }
}

export function allowControlFrame(
  kind: 'pending' | 'host' | 'member',
  controlTimes: number[] | undefined,
  message: string,
  now: number
): { allowed: boolean; nextTimes?: number[] } {
  if (kind !== 'host') return { allowed: true, nextTimes: controlTimes }
  let type: unknown
  try {
    type = (JSON.parse(message) as { type?: unknown } | null)?.type
  } catch {
    return { allowed: true, nextTimes: controlTimes }
  }
  if (typeof type !== 'string' || !CONTROL_TYPES.has(type))
    return { allowed: true, nextTimes: controlTimes }
  const kept = (controlTimes ?? []).filter((t) => now - t < CONTROL_WINDOW_MS)
  if (kept.length >= CONTROL_LIMIT) return { allowed: false, nextTimes: kept }
  kept.push(now)
  return { allowed: true, nextTimes: kept }
}

export function processLiveMessage(
  ws: CfWebSocket,
  live: h.LiveSocket,
  hub: Hub,
  sockets: Map<CfWebSocket, h.LiveSocket>,
  message: string,
  now: number
): 'ignored' | { ok: boolean; wasProbed: boolean; heartbeat?: true } {
  if (message === 'ping' || message === 'pong') {
    const wasProbed = h.touchSocket(ws, live, now)
    if (message === 'ping') live.adapter.send('pong')
    return { ok: true, wasProbed, heartbeat: true }
  }
  const rate = allowControlFrame(
    live.attachment.kind,
    live.controlTimes,
    message,
    now
  )
  live.controlTimes = rate.nextTimes
  if (!rate.allowed) return 'ignored'
  const ok = hub.receive(live.adapter, message)
  const wasProbed = ok ? h.touchSocket(ws, live, now) : false
  if (!ok) h.markClosed(ws, sockets, now)
  return { ok, wasProbed }
}

export function isInvalidFrame(message: string | ArrayBuffer): boolean {
  return (
    typeof message !== 'string' ||
    Buffer.byteLength(message, 'utf8') > MAX_FRAME_BYTES
  )
}

export function processPendingMessage(
  ws: CfWebSocket,
  live: h.LiveSocket,
  hub: Hub,
  sockets: Map<CfWebSocket, h.LiveSocket>,
  message: string,
  ownerHash: string | undefined,
  now: number
): boolean {
  const sameOwner =
    ownerHash !== undefined && live.attachment.clientHash === ownerHash
  if (hub.receive(live.adapter, message, sameOwner)) {
    const role = hub.roleOf(live.adapter)
    if (role) h.promoteSocket(ws, live, role, now)
    else live.last = now
    return true
  }
  h.markClosed(ws, sockets, now)
  return false
}

export async function purgeRoomStorage(ctx: DurableObjectState) {
  for (const ws of ctx.getWebSockets()) safeClose(ws, 4003, 'Room expired')
  await ctx.storage.deleteAll()
}

export function rejectInvalidFrame(live: h.LiveSocket, hub: Hub): boolean {
  const wasHost = live.attachment.kind === 'host'
  if (live.attachment.kind !== 'pending') hub.leave(live.adapter)
  live.adapter.close(4001, 'Invalid message')
  return wasHost
}

export function detachClosedSocket(
  ws: CfWebSocket,
  hub: Hub,
  sockets: Map<CfWebSocket, h.LiveSocket>
): 'pending' | 'host' | 'member' | undefined {
  const live = sockets.get(ws)
  const kind = live?.attachment.kind ?? h.readAttachment(ws)?.kind
  if (live) sockets.delete(ws)
  if (kind === 'pending') return 'pending'
  if (live) hub.leave(live.adapter)
  else h.leaveHibernatedSocket(ws, hub, sockets)
  return kind
}

export function restoreRoomFromStorage(
  ctx: DurableObjectState,
  stored: {
    room: string
    ownerHash?: string
    hub: Parameters<typeof Hub.restore>[0]
    idleExpiresAt: number
    wasListed: boolean
  },
  onClose: (ws: CfWebSocket) => void
) {
  const hub = Hub.restore(stored.hub)
  const sockets = new Map<CfWebSocket, h.LiveSocket>()
  h.restoreSockets(ctx, hub, sockets, Date.now(), onClose)
  return {
    roomId: stored.room,
    ownerHash: stored.ownerHash,
    hub,
    sockets,
    idleExpiresAt: stored.idleExpiresAt,
    wasListed: stored.wasListed,
    loaded: true,
  }
}

export function createInitialRoom(
  init: {
    room: string
    engine: string
    nativeEngine?: string
    ownerHash?: string
  },
  idleExpiresAt: number
) {
  const hub = new Hub(init.engine, init.nativeEngine, undefined, false)
  return {
    roomId: init.room,
    ownerHash: init.ownerHash,
    hub,
    idleExpiresAt,
    wasListed: false,
    loaded: true,
  }
}
