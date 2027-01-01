import { validTime } from '../scripts/cluster/activity-snapshot'
import type { Hub, Socket, SocketRole } from '../scripts/cluster/hub'
import { HOST_GRACE_MS } from '../scripts/cluster/hub-state'
import type { MemberState } from '../scripts/cluster/member-activity'
import { LOBBY_REFRESH_MS } from '../src/features/environments/community'
import {
  MAX_FRAME_BYTES,
  validPeerId,
} from '../src/features/environments/protocol'
import { validClientHash } from './lobby-helpers'
import {
  type CfWebSocket,
  type DurableObjectState,
  type SocketAttachment,
  safeClose,
  safeSend,
  safeSerializeAttachment,
} from './types'

export { parseRoomInit, readClientHash } from './room-control'
export { pushLobbyUpdate } from './room-sync'
export { LOBBY_REFRESH_MS }

export const HANDSHAKE_MS = 5_000
export const CLOSE_GRACE_MS = 250
export const IDLE_PROBE_MS = 5 * 60_000
export const PROBE_GRACE_MS = 30_000
export const LAST_SEEN_SYNC_MS = 60_000
export const CLOUD_SWEEP_MS = PROBE_GRACE_MS
/** Total idle probe + grace window before an unresponsive socket is closed. */
export const CLOUD_TIMEOUT_MS = IDLE_PROBE_MS + PROBE_GRACE_MS

export interface RoomSocketAttachment extends SocketAttachment {
  probedAt?: number
  clientHash?: string
  activity?: MemberState
}

export interface LiveSocket {
  ws: CfWebSocket
  adapter: Socket
  attachment: RoomSocketAttachment
  last: number
  probedAt?: number
}

export async function syncRoomAlarm(ctx: DurableObjectState, target: number) {
  const existing = await ctx.storage.getAlarm()
  if (
    existing === null ||
    target < existing - 1_000 ||
    target - existing > 10_000
  )
    await ctx.storage.setAlarm(target)
}

export function nextRoomAlarmDelay(
  sockets: Iterable<LiveSocket>,
  wasListed: boolean,
  hostLeftAt?: number,
  now = Date.now(),
  lastLobbySync = 0,
  pendingLobbySyncAt?: number
): number {
  let delay = Infinity
  if (wasListed) {
    const refreshDelay =
      lastLobbySync > 0
        ? Math.max(CLOSE_GRACE_MS, lastLobbySync + LOBBY_REFRESH_MS - now)
        : LOBBY_REFRESH_MS
    delay = Math.min(delay, refreshDelay)
  }
  if (pendingLobbySyncAt !== undefined)
    delay = Math.min(delay, Math.max(CLOSE_GRACE_MS, pendingLobbySyncAt - now))
  if (hostLeftAt !== undefined)
    delay = Math.min(
      delay,
      Math.max(CLOSE_GRACE_MS, hostLeftAt + HOST_GRACE_MS - now)
    )
  for (const s of sockets) {
    if (s.attachment.failedAt !== undefined) return CLOSE_GRACE_MS
    if (s.attachment.kind === 'pending')
      delay = Math.min(
        delay,
        Math.max(CLOSE_GRACE_MS, s.attachment.connectedAt + HANDSHAKE_MS - now)
      )
    else if (s.probedAt !== undefined)
      delay = Math.min(
        delay,
        Math.max(CLOSE_GRACE_MS, s.probedAt + PROBE_GRACE_MS - now)
      )
    else
      delay = Math.min(
        delay,
        Math.max(CLOSE_GRACE_MS, s.last + IDLE_PROBE_MS - now)
      )
  }
  return Number.isFinite(delay) ? delay : IDLE_PROBE_MS
}

export function readAttachment(
  ws: CfWebSocket
): RoomSocketAttachment | undefined {
  try {
    const raw = ws.deserializeAttachment() as RoomSocketAttachment | null
    const now = Date.now()
    if (
      !raw ||
      !validPeerId(raw.connId) ||
      !['host', 'pending', 'member'].includes(raw.kind) ||
      (raw.kind === 'member' ? !validPeerId(raw.id) : raw.id !== undefined) ||
      !validTime(raw.connectedAt, now) ||
      [raw.lastSeen, raw.probedAt, raw.failedAt].some(
        (t) => t !== undefined && !validTime(t, now)
      ) ||
      (raw.clientHash !== undefined && !validClientHash(raw.clientHash))
    )
      return
    return raw
  } catch {
    return undefined
  }
}

export function touchSocket(
  ws: CfWebSocket,
  live: LiveSocket,
  now: number
): boolean {
  const wasProbed = live.probedAt !== undefined
  live.last = now
  live.probedAt = undefined
  if (wasProbed || now - (live.attachment.lastSeen ?? 0) >= LAST_SEEN_SYNC_MS) {
    live.attachment = {
      ...live.attachment,
      lastSeen: now,
      probedAt: undefined,
    }
    safeSerializeAttachment(ws, live.attachment)
  }
  return wasProbed
}

export function promoteSocket(
  ws: CfWebSocket,
  live: LiveSocket,
  role: { kind: 'host' } | { kind: 'member'; id: string },
  now: number
) {
  live.attachment = {
    connId: live.attachment.connId,
    kind: role.kind,
    id: role.kind === 'member' ? role.id : undefined,
    connectedAt: live.attachment.connectedAt,
    lastSeen: now,
    ...(live.attachment.clientHash
      ? { clientHash: live.attachment.clientHash }
      : {}),
  }
  live.last = now
  live.probedAt = undefined
  safeSerializeAttachment(ws, live.attachment)
}

export function markClosed(
  ws: CfWebSocket,
  sockets: Map<CfWebSocket, LiveSocket>,
  now = Date.now()
) {
  const live = sockets.get(ws)
  if (!live) {
    const existing = readAttachment(ws)
    if (!existing || existing.failedAt !== undefined) return
    safeSerializeAttachment(ws, {
      connId: existing.connId,
      kind: 'pending',
      connectedAt: existing.connectedAt,
      failedAt: now,
    })
    return
  }
  sockets.delete(ws)
  if (live.attachment.failedAt !== undefined) return
  const next: RoomSocketAttachment = {
    connId: live.attachment.connId,
    kind: 'pending',
    connectedAt: live.attachment.connectedAt,
    failedAt: now,
  }
  live.attachment = next
  safeSerializeAttachment(ws, next)
}

export function makeAdapter(
  ws: CfWebSocket,
  onClose?: (ws: CfWebSocket) => void
): Socket {
  return {
    send(text: string) {
      if (Buffer.byteLength(text, 'utf8') > MAX_FRAME_BYTES) return 0
      return safeSend(ws, text) ? text.length || 1 : 0
    },
    close(code: number, reason: string) {
      onClose?.(ws)
      safeClose(ws, code, reason)
    },
  }
}

function socketRole(attachment: RoomSocketAttachment): SocketRole | undefined {
  if (attachment.kind === 'host') return { kind: 'host' }
  if (attachment.kind === 'member' && attachment.id)
    return { kind: 'member', id: attachment.id }
}

export function restoreSockets(
  ctx: DurableObjectState,
  hub: Hub,
  sockets: Map<CfWebSocket, LiveSocket>,
  now: number,
  onClose?: (ws: CfWebSocket) => void
) {
  for (const ws of ctx.getWebSockets()) {
    const attachment = readAttachment(ws)
    if (!attachment) {
      safeClose(ws, 4003, 'Session expired')
      continue
    }
    if (attachment.failedAt !== undefined) {
      safeClose(ws, 4001, 'Invalid message')
      continue
    }
    const adapter = makeAdapter(ws, onClose)
    const live: LiveSocket = {
      ws,
      adapter,
      attachment,
      last: attachment.lastSeen ?? attachment.connectedAt,
      probedAt: attachment.probedAt,
    }
    const role = socketRole(attachment)
    if (role && !hub.attach(role, adapter, attachment.activity)) {
      markClosed(ws, sockets, now)
      safeClose(ws, 4003, 'Session expired')
      continue
    }
    sockets.set(ws, live)
  }
}

export function leaveHibernatedSocket(ws: CfWebSocket, hub: Hub) {
  const att = readAttachment(ws)
  if (!att || att.kind === 'pending') return
  const socket = makeAdapter(ws)
  // A delayed close cannot replace an already attached connection.
  const role = socketRole(att)
  if (role && hub.attach(role, socket, att.activity)) hub.leave(socket)
}

export function sweepRoomSockets(
  hub: Hub,
  sockets: Map<CfWebSocket, LiveSocket>,
  now: number
): boolean {
  let changed = hub.expireAbandoned(now)
  const drop = (ws: CfWebSocket, live: LiveSocket) => {
    sockets.delete(ws)
    hub.leave(live.adapter)
    live.adapter.close(4000, 'Heartbeat timed out')
    changed = true
  }
  for (const [ws, live] of [...sockets]) {
    if (live.attachment.kind === 'pending') {
      const failed =
        live.attachment.failedAt !== undefined &&
        now - live.attachment.failedAt >= CLOSE_GRACE_MS
      if (failed || now - live.attachment.connectedAt >= HANDSHAKE_MS) {
        sockets.delete(ws)
        live.adapter.close(4000, 'Handshake timed out')
      }
    } else if (!hub.authenticated(live.adapter)) {
      drop(ws, live)
    } else if (live.probedAt !== undefined) {
      if (now - live.probedAt >= PROBE_GRACE_MS) drop(ws, live)
    } else if (now - live.last >= IDLE_PROBE_MS) {
      if (live.adapter.send('ping') === 0) drop(ws, live)
      else {
        live.probedAt = now
        live.attachment = { ...live.attachment, probedAt: now }
        safeSerializeAttachment(ws, live.attachment)
      }
    }
  }
  return changed
}
