import { randomUUID } from 'node:crypto'
import { Hub, type HubSnapshot } from '../scripts/cluster/hub'
import { canRestoreHub, validEngine } from '../scripts/cluster/hub-snapshot'
import {
  MAX_FRAME_BYTES,
  validRoom,
} from '../src/features/environments/protocol'
import { validClientHash } from './lobby-helpers'
import * as h from './room-helpers'
import { RoomTraffic } from './room-traffic'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeClose,
  safeSerializeAttachment,
  upgradeResponse,
} from './types'

const MAX_PENDING_PER_IP = 4

export interface StoredRoom {
  room: string
  ownerHash?: string
  hub: HubSnapshot
  traffic?: ReturnType<RoomTraffic['snapshot']>
  idleExpiresAt: number
  wasListed: boolean
  lastSync?: number
  lastCreditFlush?: number
  savedAt?: number
}

export function readClientHash(request: Request): string | undefined {
  const raw = request.headers.get('x-client-hash')
  return validClientHash(raw) ? raw : undefined
}

export function parseRoomInit(request: Request, body: unknown) {
  const b =
    body && typeof body === 'object' ? (body as Record<string, unknown>) : null
  if (!b || !validRoom(b.room) || !validEngine(b.engine)) return null
  const nativeEngine = validEngine(b.nativeEngine) ? b.nativeEngine : undefined
  const rawOwner =
    readClientHash(request) ??
    (validClientHash(b.ownerHash) ? b.ownerHash : undefined)
  return { room: b.room, engine: b.engine, nativeEngine, ownerHash: rawOwner }
}

export function acceptPendingSocket(
  ctx: DurableObjectState,
  request: Request,
  sockets: Map<CfWebSocket, h.LiveSocket>,
  maxPending: number,
  onClose: (ws: CfWebSocket) => void
): { response: Response; now?: number } {
  const clientHash = readClientHash(request)
  let pending = 0
  let fromIp = 0
  for (const { attachment } of sockets.values()) {
    if (attachment.kind !== 'pending') continue
    pending++
    if (clientHash && attachment.clientHash === clientHash) fromIp++
  }
  if (pending >= maxPending || fromIp >= MAX_PENDING_PER_IP)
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

export function processLiveMessage(
  ws: CfWebSocket,
  live: h.LiveSocket,
  hub: Hub,
  sockets: Map<CfWebSocket, h.LiveSocket>,
  message: string,
  now: number,
  traffic: RoomTraffic
): 'ignored' | { ok: boolean; wasProbed: boolean; heartbeat?: true } {
  if (message === 'ping' || message === 'pong') {
    if (!traffic.allowHeartbeat(live.attachment, now)) {
      hub.leave(live.adapter)
      live.adapter.close(4001, 'Heartbeat limit exceeded')
      return { ok: false, wasProbed: false }
    }
    const wasProbed = h.touchSocket(ws, live, now)
    if (message === 'ping') live.adapter.send('pong')
    return { ok: true, wasProbed, heartbeat: true }
  }
  const decision = traffic.check(live.attachment, message, now)
  if (decision === 'ignore') return 'ignored'
  // Missing commands or report prefixes require reassigning the lease.
  if (decision === 'close') {
    hub.leave(live.adapter)
    live.adapter.close(4001, 'Invalid message or traffic limit exceeded')
    return { ok: false, wasProbed: false }
  }
  const ok = hub.receive(live.adapter, message)
  const wasProbed = ok ? h.touchSocket(ws, live, now) : false
  if (!ok) {
    h.markClosed(ws, sockets, now)
    safeClose(ws, 4001, 'Invalid message')
  }
  return { ok, wasProbed }
}

export function isInvalidFrame(message: string | ArrayBuffer): boolean {
  return (
    typeof message !== 'string' ||
    message.length > MAX_FRAME_BYTES ||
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
  if (
    hub.receive(live.adapter, message, sameOwner, live.attachment.clientHash)
  ) {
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
  else h.leaveHibernatedSocket(ws, hub)
  return kind
}

export function restoreRoomFromStorage(
  ctx: DurableObjectState,
  stored: StoredRoom,
  onClose: (ws: CfWebSocket) => void
) {
  const now = Date.now()
  if (
    !validRoom(stored.room) ||
    !canRestoreHub(stored.hub) ||
    !Number.isSafeInteger(stored.idleExpiresAt) ||
    stored.idleExpiresAt < 0 ||
    stored.idleExpiresAt > now + 10 * 60_000 ||
    typeof stored.wasListed !== 'boolean' ||
    (stored.ownerHash !== undefined && !validClientHash(stored.ownerHash))
  ) {
    for (const ws of ctx.getWebSockets()) safeClose(ws, 4003, 'Room expired')
    return
  }
  const hub = Hub.restore({ ...stored.hub, openJoin: false })
  const traffic = new RoomTraffic()
  traffic.restore(stored.traffic)
  const sockets = new Map<CfWebSocket, h.LiveSocket>()
  h.restoreSockets(ctx, hub, sockets, Date.now(), onClose)
  const validStoredTime = (t: unknown) =>
    typeof t === 'number' &&
    Number.isSafeInteger(t) &&
    t > 0 &&
    t <= now + 60_000
      ? t
      : 0
  return {
    roomId: stored.room,
    traffic,
    ownerHash: stored.ownerHash,
    hub,
    sockets,
    idleExpiresAt: stored.idleExpiresAt,
    wasListed: stored.wasListed,
    lastSync: validStoredTime(stored.lastSync),
    lastCreditFlush: validStoredTime(stored.lastCreditFlush),
    lastActivityPersist: validStoredTime(stored.savedAt),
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
