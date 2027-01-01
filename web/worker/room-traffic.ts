import { type HubSnapshot, MAX_MEMBERS } from '../scripts/cluster/hub-state'
import { validPeerId } from '../src/features/environments/protocol'
import type { SocketAttachment } from './types'

interface Bucket {
  at: number
  count: number
  bytes: number
}

/** Group frames by second, retaining a bucket until its last frame expires. */
class TrafficWindow {
  private buckets: Bucket[] = []

  constructor(
    private readonly duration: number,
    private readonly maxCount: number,
    private readonly maxBytes: number
  ) {}

  expired(now: number) {
    const last = this.buckets.at(-1)
    return !last || now - last.at >= this.duration
  }

  allow(bytes: number, now: number) {
    while (this.buckets[0] && now - this.buckets[0].at >= this.duration)
      this.buckets.shift()
    let count = 1
    let size = bytes
    for (const bucket of this.buckets) {
      count += bucket.count
      size += bucket.bytes
    }
    if (count > this.maxCount || size > this.maxBytes) return false
    const last = this.buckets.at(-1)
    if (last && Math.floor(last.at / 1000) === Math.floor(now / 1000)) {
      last.at = now
      last.count++
      last.bytes += bytes
    } else this.buckets.push({ at: now, count: 1, bytes })
    return true
  }

  snapshot() {
    return this.buckets.map(({ at, count, bytes }) => ({ at, count, bytes }))
  }

  restore(raw: Bucket[] | undefined, now: number) {
    this.buckets = []
    if (!Array.isArray(raw)) return
    for (const bucket of raw.slice(-this.duration / 1000 - 1)) {
      if (!bucket) continue
      const { at, count, bytes } = bucket
      if (
        Number.isSafeInteger(at) &&
        at <= now &&
        now - at < this.duration &&
        Number.isSafeInteger(count) &&
        count > 0 &&
        count <= this.maxCount &&
        Number.isSafeInteger(bytes) &&
        bytes > 0 &&
        bytes <= this.maxBytes
      )
        this.buckets.push({ at, count, bytes })
    }
  }
}

const MiB = 1024 * 1024
const MAX_CONTROL_DROPS = 5
const MAX_HEARTBEATS_PER_MIN = 12
const MAX_IP_BUCKETS = MAX_MEMBERS
// A 64-worker helper can return 320 prefixes in ten seconds, plus jitter.
const reportWindow = () => new TrafficWindow(10_000, 512, 8 * MiB)
// Several helpers can share one network. Leave room for four full ones.
const ipReportWindow = () => new TrafficWindow(10_000, 1_536, 24 * MiB)
const heartbeatWindow = () =>
  new TrafficWindow(60_000, MAX_HEARTBEATS_PER_MIN, 1_024)

/** Counters belong to the room, never to a replaceable controller socket.
 * Persist alongside normal room writes, including host disconnects. */
export class RoomTraffic {
  // 64 slots every 2s, plus initial dispatch, stops and scheduling jitter.
  private readonly sends = new TrafficWindow(10_000, 512, 32 * MiB)
  private readonly reports = new Map<string, TrafficWindow>()
  private readonly ipReports = new Map<string, TrafficWindow>()
  private readonly heartbeats = new Map<string, TrafficWindow>()
  private readonly controls = new TrafficWindow(60_000, 30, MiB)
  private controlDrops = 0

  allowHeartbeat(
    att: Pick<SocketAttachment, 'connId' | 'kind' | 'id'>,
    now: number
  ): boolean {
    const key = att.kind === 'host' ? 'host' : (att.id ?? att.connId)
    let win = this.heartbeats.get(key)
    if (!win) {
      if (this.heartbeats.size >= MAX_MEMBERS * 2) {
        for (const [k, v] of this.heartbeats)
          if (v.expired(now)) this.heartbeats.delete(k)
        if (this.heartbeats.size >= MAX_MEMBERS * 2) return false
      }
      win = heartbeatWindow()
      this.heartbeats.set(key, win)
    }
    return win.allow(4, now)
  }

  check(
    {
      kind,
      id,
      clientHash,
    }: Pick<SocketAttachment, 'kind' | 'id'> & { clientHash?: string },
    message: string,
    now: number
  ) {
    const bytes = Buffer.byteLength(message, 'utf8')
    if (kind !== 'host') {
      if (kind !== 'member' || !id) return 'close'
      let window = this.reports.get(id)
      if (!window) {
        if (this.reports.size >= MAX_MEMBERS) this.prune(now)
        if (this.reports.size >= MAX_MEMBERS) return 'close'
        window = reportWindow()
        this.reports.set(id, window)
      }
      if (!window.allow(bytes, now)) return 'close'
      if (clientHash) {
        let ipWin = this.ipReports.get(clientHash)
        if (!ipWin) {
          if (this.ipReports.size >= MAX_IP_BUCKETS) this.prune(now)
          if (this.ipReports.size >= MAX_IP_BUCKETS) return 'close'
          ipWin = ipReportWindow()
          this.ipReports.set(clientHash, ipWin)
        }
        if (!ipWin.allow(bytes, now)) return 'close'
      }
      return 'allow'
    }
    let type: unknown
    try {
      type = JSON.parse(message)?.type
    } catch {
      return 'close'
    }
    if (type === 'send') return this.sends.allow(bytes, now) ? 'allow' : 'close'
    if (this.controls.allow(bytes, now)) {
      this.controlDrops = 0
      return 'allow'
    }
    this.controlDrops++
    return this.controlDrops > MAX_CONTROL_DROPS ? 'close' : 'ignore'
  }

  private prune(now: number, members?: HubSnapshot['members']) {
    const ids = members && new Set(members.map(({ peer }) => peer.id))
    for (const [id, window] of this.reports)
      if (window.expired(now) || (ids && !ids.has(id))) this.reports.delete(id)
    for (const [ip, window] of this.ipReports)
      if (window.expired(now)) this.ipReports.delete(ip)
    for (const [k, window] of this.heartbeats)
      if (window.expired(now)) this.heartbeats.delete(k)
  }

  snapshot(members?: HubSnapshot['members']) {
    this.prune(Date.now(), members)
    return {
      sends: this.sends.snapshot(),
      reports: Array.from(this.reports, ([id, window]) => ({
        id,
        buckets: window.snapshot(),
      })),
      controls: this.controls.snapshot(),
    }
  }

  restore(saved?: ReturnType<RoomTraffic['snapshot']>) {
    const now = Date.now()
    this.sends.restore(saved?.sends, now)
    this.reports.clear()
    if (Array.isArray(saved?.reports)) {
      for (const entry of saved.reports.slice(0, MAX_MEMBERS)) {
        // Older snapshots held a single unkeyed list of buckets.
        if (!validPeerId(entry?.id)) continue
        const window = reportWindow()
        window.restore(entry.buckets, now)
        if (!window.expired(now)) this.reports.set(entry.id, window)
      }
    }
    this.controls.restore(saved?.controls, now)
  }
}
