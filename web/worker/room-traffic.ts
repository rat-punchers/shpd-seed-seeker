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
// A 64-worker helper can return 320 prefixes in ten seconds, plus jitter.
const reportWindow = () => new TrafficWindow(10_000, 512, 8 * MiB)

/** Counters belong to the room, never to a replaceable controller socket.
 * Persist alongside normal room writes, including host disconnects. */
export class RoomTraffic {
  // 64 slots every 2s, plus initial dispatch, stops and scheduling jitter.
  private readonly sends = new TrafficWindow(10_000, 512, 32 * MiB)
  private readonly reports = new Map<string, TrafficWindow>()
  private readonly controls = new TrafficWindow(60_000, 30, MiB)

  check(
    { kind, id }: Pick<SocketAttachment, 'kind' | 'id'>,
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
      // Charge every helper frame, including unknown types ignored by Hub.
      return window.allow(bytes, now) ? 'allow' : 'close'
    }
    let type: unknown
    try {
      type = JSON.parse(message)?.type
    } catch {
      return 'close'
    }
    if (type === 'send') return this.sends.allow(bytes, now) ? 'allow' : 'close'
    return this.controls.allow(bytes, now) ? 'allow' : 'ignore'
  }

  private prune(now: number, members?: HubSnapshot['members']) {
    const ids = members && new Set(members.map(({ peer }) => peer.id))
    for (const [id, window] of this.reports)
      if (window.expired(now) || (ids && !ids.has(id))) this.reports.delete(id)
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
