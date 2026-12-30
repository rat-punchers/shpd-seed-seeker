import type { ParsedSeed } from '../../engine/types'
import { AppStore } from '../../shared/store/persistent'
import type {
  SearchWorkerRequest,
  SearchWorkerResponse,
} from '../search/protocol'
import { distributeSegments } from '../search/refine'
import { MAX_POOL_QUERY_BYTES } from './pool-protocol'

const WATCHDOG_MS = 5 * 60_000
export const MAX_PACKET_MATCHES = 256
export const MAX_PACKET_MATCH_BYTES = 384 * 1024
export const MAX_CACHED_QUERIES = 256
const utf8 = new TextEncoder()

/** LRU-bounded query cache that never evicts the currently active job. */
export function cachePoolQuery(
  queries: Map<string, string>,
  jobId: string,
  queryJson?: string,
  activeJobId?: string,
  max = MAX_CACHED_QUERIES
): string | undefined {
  const existing = queryJson ?? queries.get(jobId)
  if (!existing || utf8.encode(existing).byteLength > MAX_POOL_QUERY_BYTES)
    return undefined
  queries.delete(jobId)
  queries.set(jobId, existing)
  for (const key of queries.keys()) {
    if (queries.size <= max) break
    if (key !== jobId && key !== activeJobId) queries.delete(key)
  }
  return existing
}

export interface PoolVolunteerState {
  active: boolean
  pausedBySearch: boolean
  status: 'idle' | 'connecting' | 'working' | 'standby' | 'paused' | 'error'
  workers: number
  rate: number
  tested: number
  packets: number
  matches: number
  poolVolunteers: number
  poolSearches: number
  error?: string
}

const defaultWorkers = () =>
  typeof navigator !== 'undefined'
    ? Math.max(
        1,
        Math.min(8, Math.floor((navigator.hardwareConcurrency ?? 4) / 2))
      )
    : 2

export const $poolVolunteer = new AppStore<PoolVolunteerState>({
  active: false,
  pausedBySearch: false,
  status: 'idle',
  workers: defaultWorkers(),
  rate: 0,
  tested: 0,
  packets: 0,
  matches: 0,
  poolVolunteers: 0,
  poolSearches: 0,
})

export interface PacketResult {
  jobId: string
  leaseId: number
  from: number
  to: number
  elapsedMs: number
  matches: ParsedSeed[]
}

interface SliceState {
  from: number
  to: number
  scanned: number
  reportedScanned: boolean
}

interface ActivePacket {
  jobId: string
  leaseId: number
  from: number
  to: number
  startedAt: number
  pending: number
  slices: SliceState[]
  matches: ParsedSeed[]
  matchBytes: number
  sessionId: number
  watchdog: ReturnType<typeof setTimeout>
}

/** Runs one pool work packet across N local WASM scan workers. */
export class PoolPacketRunner {
  private workers: Worker[] = []
  private packet?: ActivePacket
  private nextSession = -100_000

  constructor(
    private readonly onDone: (result: PacketResult) => void,
    private readonly onFailed: (jobId: string, leaseId: number) => void
  ) {}

  get activeJobId(): string | undefined {
    return this.packet?.jobId
  }

  run(
    jobId: string,
    leaseId: number,
    from: number,
    to: number,
    queryJson: string,
    workerCount: number
  ) {
    this.abort()
    const slices = distributeSegments(
      [{ startSeed: from, endSeedExclusive: to }],
      workerCount
    ).filter((s) => s.length > 0)
    if (!slices.length) return this.onFailed(jobId, leaseId)
    const sessionId = this.nextSession--
    this.ensure(slices.length)
    const watchdog = setTimeout(() => {
      this.abort()
      this.teardown()
      this.onFailed(jobId, leaseId)
    }, WATCHDOG_MS)
    this.packet = {
      jobId,
      leaseId,
      from,
      to,
      startedAt: performance.now(),
      pending: slices.length,
      slices: slices.map((segs) => ({
        from: segs[0]?.startSeed ?? from,
        to: segs.at(-1)?.endSeedExclusive ?? to,
        scanned: 0,
        reportedScanned: false,
      })),
      matches: [],
      matchBytes: 2,
      sessionId,
      watchdog,
    }
    slices.forEach((segments, i) => {
      this.workers[i]?.postMessage({
        type: 'search:start',
        queryJson,
        segments,
        sessionId,
      } satisfies SearchWorkerRequest)
    })
  }

  abort() {
    if (!this.packet) return
    clearTimeout(this.packet.watchdog)
    const msg: SearchWorkerRequest = {
      type: 'search:stop',
      sessionId: this.packet.sessionId,
    }
    for (const w of this.workers) w.postMessage(msg)
    this.packet = undefined
  }

  teardown() {
    this.abort()
    for (const w of this.workers) w.terminate()
    this.workers = []
  }

  private ensure(count: number) {
    while (this.workers.length < count) {
      const w = new Worker(new URL('../search/worker.ts', import.meta.url), {
        type: 'module',
      })
      w.addEventListener('message', ({ data }) =>
        this.onMessage(w, data as SearchWorkerResponse)
      )
      w.addEventListener('error', () => this.onWorkerError(w))
      this.workers.push(w)
    }
  }

  private onWorkerError(worker: Worker) {
    const idx = this.workers.indexOf(worker)
    if (idx !== -1) {
      this.workers.splice(idx, 1)
      worker.terminate()
    }
    const pkt = this.packet
    if (!pkt) return
    const { jobId, leaseId } = pkt
    this.abort()
    this.onFailed(jobId, leaseId)
  }

  private recordScanned(pkt: ActivePacket, worker: Worker, scanned?: number[]) {
    if (!Array.isArray(scanned) || !scanned.length) return
    const slice = pkt.slices[this.workers.indexOf(worker)]
    if (!slice) return
    const total = scanned.reduce((sum, n) => sum + Math.max(n, 0), 0)
    slice.scanned = Math.max(
      slice.scanned,
      Math.min(slice.to - slice.from, total)
    )
    slice.reportedScanned = true
  }

  private finishCapped(pkt: ActivePacket, incoming: ParsedSeed[]) {
    let limitTo = pkt.from
    for (const s of pkt.slices) {
      const covered = s.from + s.scanned
      limitTo = Math.min(covered, s.to)
      if (covered < s.to) break
    }
    const candidates = [...pkt.matches, ...incoming]
      .filter((m) => m.value >= pkt.from && m.value < limitTo)
      .sort((a, b) => a.value - b.value)
    let bytes = 2
    const kept: ParsedSeed[] = []
    for (const match of candidates) {
      const size =
        utf8.encode(JSON.stringify(match)).byteLength + (kept.length ? 1 : 0)
      if (
        kept.length >= MAX_PACKET_MATCHES ||
        bytes + size > MAX_PACKET_MATCH_BYTES
      ) {
        limitTo = Math.min(limitTo, match.value)
        break
      }
      kept.push(match)
      bytes += size
    }
    const { jobId, leaseId, from, startedAt } = pkt
    this.abort()
    if (limitTo <= from) return this.onFailed(jobId, leaseId)
    this.onDone({
      jobId,
      leaseId,
      from,
      to: limitTo,
      elapsedMs: Math.max(1, Math.round(performance.now() - startedAt)),
      matches: kept.filter((m) => m.value < limitTo),
    })
  }

  private onMessage(worker: Worker, msg: SearchWorkerResponse) {
    const pkt = this.packet
    if (!pkt || !('sessionId' in msg) || msg.sessionId !== pkt.sessionId) return
    if (msg.type === 'search:progress') {
      this.recordScanned(pkt, worker, msg.scanned)
      if (!msg.matches.length) return
      const bytes = utf8.encode(JSON.stringify(msg.matches)).byteLength
      if (
        pkt.matches.length + msg.matches.length >= MAX_PACKET_MATCHES ||
        pkt.matchBytes + bytes > MAX_PACKET_MATCH_BYTES
      )
        return this.finishCapped(pkt, msg.matches)
      pkt.matches.push(...msg.matches)
      pkt.matchBytes += bytes
    } else if (msg.type === 'search:error' || msg.type === 'search:stopped') {
      const { jobId, leaseId } = pkt
      this.abort()
      this.onFailed(jobId, leaseId)
    } else if (msg.type === 'search:done') {
      this.recordScanned(pkt, worker, msg.scanned)
      if (--pkt.pending > 0) return
      clearTimeout(pkt.watchdog)
      this.packet = undefined
      const total = pkt.slices.reduce((sum, s) => sum + s.scanned, 0)
      if (
        pkt.to > pkt.from &&
        total === 0 &&
        pkt.slices.some((s) => s.reportedScanned)
      )
        return this.onFailed(pkt.jobId, pkt.leaseId)
      pkt.matches.sort((a, b) => a.value - b.value)
      this.onDone({
        jobId: pkt.jobId,
        leaseId: pkt.leaseId,
        from: pkt.from,
        to: pkt.to,
        elapsedMs: Math.max(1, Math.round(performance.now() - pkt.startedAt)),
        matches: pkt.matches,
      })
    }
  }
}
