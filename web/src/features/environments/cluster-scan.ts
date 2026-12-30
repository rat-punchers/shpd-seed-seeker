import {
  recordProgress,
  runSaturated,
  settleRun,
} from '../search/coordinator-state'
import { beginGpuSession, stopLocalGpu } from '../search/gpu-control'
import type { ScanMessage, WorkerPool } from '../search/pool'
import type { SearchWorkerRequest } from '../search/protocol'
import { flushDisplacedTabs, tabSearch, updateTabSearch } from '../search/tabs'
import type { SeedRange } from '../search/traversal'
import { Meter } from './activity'
import { $contributions, controller, LOCAL } from './controller'
import { MAX_FRAME_BYTES, type Report, TIMEOUT_MS } from './protocol'
import { type Lease, Ranges } from './ranges'

const MAX_REMOTE_QUERY_BYTES = 510 * 1024
const utf8 = new TextEncoder()

/** A short first assignment measures this slot. Aim for two seconds of
 * work between requests; slow queries still report individual prefixes. */
function nextSize(lease: Lease, now: number) {
  const duration = Math.max(1, now - lease.startedAt)
  const perMs = (lease.cursor - lease.range.startSeed) / duration
  return Math.min(16_777_216, Math.max(8, Math.round(perMs * 2_000)))
}

type LocalMessage = Exclude<
  ScanMessage,
  { type: 'filter:result' | 'filter:error' }
>

/** Find owns both scheduling and the committed checkpoint. The hub only
 * routes commands and reports; it never has to replay an event log. */
export class ClusterScan {
  private readonly ranges: Ranges
  private readonly sizes = new Map<string, number>()
  private readonly meters = new Map<string, Meter>()
  private readonly errors = new Map<string, string>()
  private readonly subscription: { unsubscribe: () => void }
  private readonly timer: ReturnType<typeof setInterval>
  private stopped = false
  private localWorkers: Worker[] = []
  private readonly queryTooLarge: boolean

  constructor(
    private readonly tab: number,
    private readonly sessionId: number,
    private readonly queryJson: string,
    remainder: SeedRange[],
    private readonly pool: WorkerPool,
    private readonly localCount: number
  ) {
    this.queryTooLarge =
      utf8.encode(queryJson).byteLength > MAX_REMOTE_QUERY_BYTES ||
      utf8.encode(JSON.stringify(queryJson)).byteLength + 512 > MAX_FRAME_BYTES
    this.ranges = new Ranges(remainder)
    this.subscription = controller.subscribe(({ status }) => {
      if (status === 'closed') {
        this.finish()
        flushDisplacedTabs()
      } else this.refresh()
    })
    controller.report = (id, report) => this.accept(id, report)
    this.timer = setInterval(() => this.tick(), 500)
    this.refresh()
  }

  localMessage(slot: number, message: LocalMessage) {
    const job = message.sessionId
    const lease = this.ranges.active.get(job)
    if (!lease || lease.id !== LOCAL || slot !== lease.slot) return
    // A normal terminal message follows the last committed prefix. If
    // this lease is still active, the local scan ended prematurely.
    if (message.type !== 'search:progress')
      return this.accept(LOCAL, { type: 'failed', job })
    const to = lease.range.startSeed + (message.scanned[0] ?? 0)
    if (to === lease.cursor) return
    this.accept(LOCAL, {
      type: 'progress',
      job,
      from: lease.cursor,
      to,
      matches: message.matches,
    })
  }

  private accept(id: string, report: Report) {
    if (this.stopped) return
    const now = performance.now()
    const lease = this.ranges.commit(id, report, now)
    if (lease === 'stale') return
    if (typeof lease === 'string' || report.type === 'failed') {
      this.errors.set(
        id,
        lease === 'invalid' ? 'Invalid progress' : 'Scan failed'
      )
      this.refresh()
      return
    }
    const count = report.to - report.from
    this.meters.get(id)?.add(count, report.matches.length, now)
    const remaining = this.ranges.remaining()
    updateTabSearch(this.tab, (state) =>
      recordProgress(
        { ...state, segments: [remaining] },
        state.tested + count,
        report.matches,
        now,
        // Publish the sum on the same clock as the per-device meters.
        { rate: state.rate, rateSamples: [] }
      )
    )
    const state = tabSearch(this.tab)
    if (!state || !remaining.length || runSaturated(state)) {
      this.finish('completed')
    } else if (lease.cursor === lease.range.endSeedExclusive) {
      this.sizes.set(`${id}/${lease.slot}`, nextSize(lease, now))
      this.assign(id, lease.slot)
    }
  }

  private assign(id: string, slot: number) {
    if (id !== LOCAL && this.queryTooLarge) return
    const size = this.sizes.get(`${id}/${slot}`) ?? 256
    const lease = this.ranges.take(id, slot, size, performance.now())
    if (!lease) return
    const { job, range } = lease
    if (!this.meters.has(id)) this.meters.set(id, new Meter())
    if (id === LOCAL) {
      beginGpuSession(this.sessionId, this.queryJson)
      this.localWorkers[slot]?.postMessage({
        type: 'search:start',
        queryJson: this.queryJson,
        segments: [range],
        sessionId: job,
        gpuSessionId: this.sessionId,
      } satisfies SearchWorkerRequest)
    } else {
      controller.send({
        type: 'send',
        id,
        command: {
          type: 'scan',
          job,
          slot,
          range,
          queryJson: this.queryJson,
        },
      })
    }
  }

  private withdraw(lease: Lease) {
    this.ranges.release(lease)
    if (lease.id === LOCAL) {
      this.localWorkers[lease.slot]?.postMessage({
        type: 'search:stop',
        sessionId: lease.job,
      } satisfies SearchWorkerRequest)
    } else {
      controller.send({
        type: 'send',
        id: lease.id,
        command: { type: 'stop', slot: lease.slot },
      })
    }
  }

  /** A disconnected, disabled or slow helper cannot hold the search open.
   * Its confirmed prefixes stay counted and only its tails go back. */
  private refresh() {
    if (this.stopped) return
    const state = controller.state
    const { peers, local } = state
    const slots = new Map<string, number>()
    if (local) {
      slots.set(LOCAL, this.localCount)
      if (!this.errors.has(LOCAL) && !this.localWorkers.length) {
        try {
          this.localWorkers = this.pool.ensure(this.localCount)
        } catch {
          this.meters.set(LOCAL, new Meter())
          this.errors.set(LOCAL, 'Could not start workers')
        }
      }
    }
    for (const peer of peers) {
      if (!peer.online || !peer.enabled) continue
      slots.set(peer.id, peer.workers)
      if (this.queryTooLarge) {
        if (!this.meters.has(peer.id)) this.meters.set(peer.id, new Meter())
        this.errors.set(peer.id, 'Query too large')
      }
    }
    for (const id of this.errors.keys()) {
      if (!slots.has(id)) this.errors.delete(id)
      else slots.delete(id)
    }
    if (!slots.has(LOCAL)) stopLocalGpu(this.sessionId)
    const busy = new Set<string>()
    for (const lease of this.ranges.active.values()) {
      if ((slots.get(lease.id) ?? 0) <= lease.slot) this.withdraw(lease)
      else busy.add(`${lease.id}/${lease.slot}`)
      if (state !== controller.state) return
    }
    let workers = 0
    for (const [id, count] of slots) {
      workers += count
      for (let slot = 0; slot < count; slot++) {
        if (!busy.has(`${id}/${slot}`)) this.assign(id, slot)
        // A send can disconnect the socket and synchronously reassign
        // the tail. Never continue dispatching against that old roster.
        if (state !== controller.state) return
      }
    }
    updateTabSearch(this.tab, (state) => ({
      ...state,
      workerCount: workers,
      ...(workers === 0 ? { rate: 0, rateSamples: [] } : {}),
    }))
    this.publish()
  }

  private tick() {
    const now = performance.now()
    let expired = false
    for (const lease of this.ranges.active.values()) {
      if (now - lease.lastProgress <= TIMEOUT_MS) continue
      this.errors.set(lease.id, 'No progress')
      expired = true
    }
    if (expired) this.refresh()
    else this.publish()
  }

  private publish() {
    const active = new Set(
      Array.from(this.ranges.active.values(), (lease) => lease.id)
    )
    const byId = Object.fromEntries(
      Array.from(this.meters, ([id, meter]) => [
        id,
        {
          ...meter.read(active.has(id)),
          active: active.has(id),
          error: this.stopped ? undefined : this.errors.get(id),
        },
      ])
    )
    const rate = Object.values(byId).reduce((sum, item) => sum + item.rate, 0)
    if (!this.stopped && tabSearch(this.tab)?.rate !== rate)
      updateTabSearch(this.tab, (state) => ({ ...state, rate }))
    $contributions.set({
      sessionId: this.sessionId,
      byId,
      waiting: !this.stopped && !active.size,
    })
  }

  /** Unreported work remains in the checkpoint, including a final chunk
   * still in transit at Pause. A new run always issues fresh job IDs. */
  finish(
    status: 'completed' | 'cancelled' | 'failed' = 'cancelled',
    error?: string
  ) {
    if (this.stopped) return
    this.stopped = true
    this.subscription.unsubscribe()
    controller.report = undefined
    clearInterval(this.timer)
    for (const lease of this.ranges.active.values()) this.withdraw(lease)
    for (const peer of controller.state.peers) {
      if (peer.online)
        controller.send({
          type: 'send',
          id: peer.id,
          command: { type: 'stop' },
        })
    }
    this.publish()
    updateTabSearch(this.tab, (state) =>
      settleRun({
        ...state,
        state: status,
        error,
        elapsed: performance.now() - state.startedAt,
      })
    )
  }
}
