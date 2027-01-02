import type { ParsedSeed } from '../../engine/types'
import { BorrowedGpu, type HelperGpu } from '../search/gpu-loan'
import type {
  SearchWorkerRequest,
  SearchWorkerResponse,
} from '../search/protocol'
import { distributeSegments } from '../search/refine'
import { GUILD_PACE, paceDelay } from './pacing'

export {
  cachePoolQuery,
  MAX_CACHED_QUERIES,
  MAX_CACHED_QUERY_BYTES,
} from './pool-query-cache'
export { $poolVolunteer, type PoolVolunteerState } from './pool-volunteer-state'

const WATCHDOG_MS = 5 * 60_000
export const MAX_PACKET_MATCHES = 256
export const MAX_PACKET_MATCH_BYTES = 64 * 1024
/** The guild counts a packet cut short sooner than 500 ms as failed, unless
 * its matches are at the limit. */
const MIN_PARTIAL_MS = 550
const utf8 = new TextEncoder()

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
  /** The watchdog, then the pacing of a finished packet. */
  timer: ReturnType<typeof setTimeout>
  finished: boolean
}

/** Runs one pool work packet across N local WASM scan workers. */
export class PoolPacketRunner {
  readonly queries = new Map<string, string>()
  private workers: Worker[] = []
  private packet?: ActivePacket
  private nextSession = -100_000

  constructor(
    private readonly onDone: (result: PacketResult) => void,
    private readonly onFailed: (jobId: string, leaseId: number) => void,
    private readonly gpu: HelperGpu = new BorrowedGpu()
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
    try {
      this.ensure(slices.length)
    } catch {
      this.teardown()
      return this.onFailed(jobId, leaseId)
    }
    const timer = setTimeout(() => {
      if (this.packet?.sessionId !== sessionId) return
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
      timer,
      finished: false,
    }
    const gpuSessionId = this.gpu.use(queryJson)
    slices.forEach((segments, i) => {
      this.workers[i]?.postMessage({
        type: 'search:start',
        queryJson,
        segments,
        sessionId,
        gpuSessionId,
      } satisfies SearchWorkerRequest)
    })
  }

  abort() {
    if (!this.packet) return
    clearTimeout(this.packet.timer)
    this.stopWorkers(this.packet)
    this.packet = undefined
  }

  private stopWorkers({ sessionId }: ActivePacket) {
    const msg: SearchWorkerRequest = { type: 'search:stop', sessionId }
    for (const w of this.workers) w.postMessage(msg)
  }

  /** No packets for now. The workers stay for the next one. */
  rest() {
    this.abort()
    this.gpu.rest()
  }

  teardown() {
    this.abort()
    this.queries.clear()
    for (const w of this.workers) this.end(w)
    this.workers = []
    this.gpu.close()
  }

  private end(worker: Worker) {
    this.gpu.detach(worker)
    worker.terminate()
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
      this.gpu.attach(w)
    }
  }

  private onWorkerError(worker: Worker) {
    const idx = this.workers.indexOf(worker)
    if (idx < 0) return
    this.workers.splice(idx, 1)
    this.end(worker)
    const pkt = this.packet
    if (!pkt || pkt.finished || idx >= pkt.slices.length) return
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
    this.stopWorkers(pkt)
    if (limitTo <= pkt.from) {
      this.abort()
      return this.onFailed(pkt.jobId, pkt.leaseId)
    }
    this.finish(
      pkt,
      limitTo,
      kept.filter((m) => m.value < limitTo)
    )
  }

  /** Reports the packet once the guild will believe its speed. Until then it
   * stays the active packet, so an abort still drops it. */
  private finish(pkt: ActivePacket, to: number, matches: ParsedSeed[]) {
    clearTimeout(pkt.timer)
    pkt.finished = true
    const { jobId, leaseId, from } = pkt
    const elapsed = performance.now() - pkt.startedAt
    const early = to < pkt.to && matches.length < MAX_PACKET_MATCHES
    const wait = Math.max(
      paceDelay(GUILD_PACE, to - from, elapsed),
      early ? Math.ceil(MIN_PARTIAL_MS - elapsed) : 0
    )
    if (wait > 0) {
      pkt.timer = setTimeout(() => this.finish(pkt, to, matches), wait)
      return
    }
    this.packet = undefined
    const elapsedMs = Math.max(1, Math.round(elapsed))
    this.onDone({ jobId, leaseId, from, to, elapsedMs, matches })
  }

  private onMessage(worker: Worker, msg: SearchWorkerResponse) {
    if (msg.type === 'gpu:timeout') return this.gpu.timedOut(msg)
    const pkt = this.packet
    if (!pkt || pkt.finished) return
    if (!('sessionId' in msg) || msg.sessionId !== pkt.sessionId) return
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
      const total = pkt.slices.reduce((sum, s) => sum + s.scanned, 0)
      if (
        pkt.to > pkt.from &&
        total === 0 &&
        pkt.slices.some((s) => s.reportedScanned)
      ) {
        this.abort()
        return this.onFailed(pkt.jobId, pkt.leaseId)
      }
      pkt.matches.sort((a, b) => a.value - b.value)
      this.finish(pkt, pkt.to, pkt.matches)
    }
  }
}
