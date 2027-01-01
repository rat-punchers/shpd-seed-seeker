import { validPeerId } from '../src/features/environments/protocol'
import type { PoolContext } from './pool-handlers'
import * as ps from './pool-state'
import { validLeaseId } from './pool-validation'
import { type CfWebSocket, safeClose, safeSend } from './types'

const MAX_FRAMES_PER_WINDOW = 128
const MAX_IP_FRAMES_PER_WINDOW = 256
const MAX_HEARTBEATS_PER_MIN = 12
const MAX_IP_HEARTBEATS_PER_MIN = 32
const WINDOW_MS = 10_000
const HEARTBEAT_WINDOW_MS = 60_000
const MAX_IP_BUCKETS = 2_048

function bumpWindow(
  map: Map<string, { until: number; count: number }>,
  key: string,
  limit: number,
  windowMs: number,
  now: number
): boolean {
  let win = map.get(key)
  if (!win || now >= win.until) {
    if (!win && map.size >= MAX_IP_BUCKETS) {
      for (const [k, v] of map) if (now >= v.until) map.delete(k)
      if (map.size >= MAX_IP_BUCKETS) return false
    }
    win = { until: now + windowMs, count: 0 }
    map.set(key, win)
  }
  return ++win.count <= limit
}

// Invalid JSON/binary frames close immediately. Count even ignored messages
// (stale lease IDs, unsolicited pongs, etc.) before parsing a payload.
export class PoolFrameBudget {
  private readonly windows = new WeakMap<
    CfWebSocket,
    { until: number; count: number }
  >()
  private readonly heartbeats = new WeakMap<
    CfWebSocket,
    { until: number; count: number }
  >()
  private readonly ipWindows = new Map<
    string,
    { until: number; count: number }
  >()
  private readonly ipHeartbeats = new Map<
    string,
    { until: number; count: number }
  >()

  private bumpSocket(
    map: WeakMap<CfWebSocket, { until: number; count: number }>,
    ws: CfWebSocket,
    limit: number,
    windowMs: number,
    now: number
  ): boolean {
    let win = map.get(ws)
    if (!win || now >= win.until) {
      win = { until: now + windowMs, count: 0 }
      map.set(ws, win)
    }
    return ++win.count <= limit
  }

  /**
   * Pre-hydration fast path: rejects binary/oversized frames and answers
   * ping/pong heartbeats from socket attachments without waking SQLite.
   */
  fastCheck(
    ws: CfWebSocket,
    message: string | ArrayBuffer,
    now: number
  ): 'continue' | 'handled' | 'close' {
    if (typeof message !== 'string') {
      safeClose(ws, 4001, 'Invalid message')
      return 'close'
    }
    if (message.length > ps.MAX_POOL_FRAME_BYTES) {
      safeClose(ws, 4001, 'Frame too large')
      return 'close'
    }
    if (message !== 'ping' && message !== 'pong') return 'continue'
    const att = ps.readPoolAttachment(ws)
    if (!att || att.kind === 'pending') {
      safeClose(ws, 4001, 'Handshake required')
      return 'close'
    }
    if (
      !this.bumpSocket(
        this.heartbeats,
        ws,
        MAX_HEARTBEATS_PER_MIN,
        HEARTBEAT_WINDOW_MS,
        now
      ) ||
      (att.clientHash &&
        !bumpWindow(
          this.ipHeartbeats,
          att.clientHash,
          MAX_IP_HEARTBEATS_PER_MIN,
          HEARTBEAT_WINDOW_MS,
          now
        ))
    ) {
      safeClose(ws, 4001, 'Too many heartbeats')
      return 'close'
    }
    if (message === 'ping' && !safeSend(ws, 'pong')) return 'close'
    return 'handled'
  }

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
    const clientHash =
      ctx.volunteers.get(ws)?.clientHash ?? ctx.searchers.get(ws)?.clientHash
    if (
      !this.bumpSocket(
        this.windows,
        ws,
        MAX_FRAMES_PER_WINDOW,
        WINDOW_MS,
        now
      ) ||
      (clientHash &&
        !bumpWindow(
          this.ipWindows,
          clientHash,
          MAX_IP_FRAMES_PER_WINDOW,
          WINDOW_MS,
          now
        ))
    )
      return close('Too many messages')
    if (typeof message !== 'string') return close('Invalid message')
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
