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
import { CommunityRun } from './community-run'
import { $contributions, controller, LOCAL } from './controller'
import { poolQueryTooLarge } from './pool-protocol'
import type { Report } from './protocol'
import * as r from './ranges'
import {
  pruneDepartedPeers,
  remoteMatchesValid,
  summarizeContributions,
  syncRemotePeers,
  validRemoteProgress,
} from './verify-remote'

const MAX_PUBLIC_SLOTS = 64

type LocalMessage = Extract<ScanMessage, { sessionId: number }>

/** Find owns both scheduling and the committed checkpoint. The hub only
 * routes commands and reports; it never has to replay an event log. */
export class ClusterScan {
  private readonly ranges: r.Ranges
  private readonly sizes = new Map<string, number>()
  private readonly meters = new Map<string, Meter>()
  private readonly errors = new Map<string, string>()
  private readonly quarantinedPeers = new Set<string>()
  private readonly matchedJobs = new Set<number>()
  private readonly subscription: { unsubscribe: () => void }
  private readonly timer: ReturnType<typeof setInterval>
  private stopped = false
  private localWorkers: Worker[] = []
  private readonly community: CommunityRun
  private readonly queryTooLarge: boolean

  constructor(
    private readonly tab: number,
    private readonly sessionId: number,
    private readonly queryJson: string,
    remainder: SeedRange[],
    private readonly pool: WorkerPool,
    private readonly localCount: number,
    probability?: number | null
  ) {
    const search = { tab, sessionId, queryJson, probability }
    const done = () => this.finish('completed')
    this.community = new CommunityRun(search, done)
    this.queryTooLarge = poolQueryTooLarge(queryJson)
    this.ranges = new r.Ranges(remainder)
    this.subscription = controller.subscribe(({ status }) => {
      if (status !== 'closed') return this.refresh()
      this.finish()
      flushDisplacedTabs()
    })
    controller.report = (id, report) => this.accept(id, report)
    this.timer = setInterval(() => this.tick(), 500)
    this.community.publish('searching')
    this.refresh()
  }

  localMessage(slot: number, message: LocalMessage) {
    const job = message.sessionId
    const lease = this.ranges.active.get(job)
    if (!lease || lease.id !== LOCAL || slot !== lease.slot) return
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

  private quarantine(id: string, reason: string) {
    this.errors.set(id, reason)
    if (id !== LOCAL) this.quarantinedPeers.add(id)
  }

  private rejectPeer(id: string, reason: string) {
    this.quarantine(id, reason)
    this.refresh()
  }

  private accept(id: string, report: Report) {
    if (this.stopped) return
    const active = this.ranges.active.get(report.job)
    const now = performance.now()
    if (id !== LOCAL && active?.id === id && report.type === 'progress') {
      if (!validRemoteProgress(active, report))
        return this.rejectPeer(id, 'Invalid progress')
      if (!remoteMatchesValid(this.queryJson, report.matches))
        return this.rejectPeer(id, 'Unverified match')
      if (
        r.implausibleRemoteSpeed(
          active,
          report,
          this.matchedJobs.has(report.job),
          now
        )
      )
        return this.rejectPeer(id, 'Implausible speed')
    }
    const lease = this.ranges.commit(id, report, now)
    if (lease === 'stale') return
    if (typeof lease === 'string' || report.type === 'failed')
      return this.rejectPeer(
        id,
        lease === 'invalid' ? 'Invalid progress' : 'Scan failed'
      )
    if (report.matches.length) this.matchedJobs.add(report.job)
    this.community.record(report)
    const count = report.to - report.from
    this.meters.get(id)?.add(count, report.matches.length, now)
    const remaining = this.ranges.remaining()
    updateTabSearch(this.tab, (s) =>
      recordProgress(
        { ...s, segments: [remaining] },
        s.tested + count,
        report.matches,
        now,
        { rate: s.rate, rateSamples: [] }
      )
    )
    const state = tabSearch(this.tab)
    if (!state || !remaining.length || runSaturated(state))
      this.finish('completed')
    else if (lease.cursor === lease.range.endSeedExclusive) {
      this.matchedJobs.delete(lease.job)
      const cap = id === LOCAL ? undefined : r.MAX_REMOTE_CHUNK
      const ms =
        id !== LOCAL && controller.state.cloud ? r.CLOUD_CHUNK_MS : undefined
      this.sizes.set(`${id}/${lease.slot}`, r.nextSize(lease, now, cap, ms))
      this.assign(id, lease.slot)
    }
  }

  private assign(id: string, slot: number) {
    if (id !== LOCAL && this.queryTooLarge) return
    const size = this.sizes.get(`${id}/${slot}`) ?? 256
    const lease = this.ranges.take(id, slot, size, performance.now())
    if (!lease) return
    const { job, range } = lease
    if (!this.meters.has(id))
      this.meters.set(
        id,
        new Meter(id !== LOCAL && controller.state.cloud ? 15_000 : undefined)
      )
    if (id === LOCAL) {
      beginGpuSession(this.sessionId, this.queryJson)
      const msg: SearchWorkerRequest = {
        type: 'search:start',
        queryJson: this.queryJson,
        segments: [range],
        sessionId: job,
        gpuSessionId: this.sessionId,
      }
      this.localWorkers[slot]?.postMessage(msg)
      return
    }
    controller.send({
      type: 'send',
      id,
      command: { type: 'scan', job, slot, range, queryJson: this.queryJson },
    })
  }

  private withdraw(lease: r.Lease) {
    this.matchedJobs.delete(lease.job)
    this.ranges.release(lease)
    if (lease.id === LOCAL)
      this.localWorkers[lease.slot]?.postMessage({
        type: 'search:stop',
        sessionId: lease.job,
      } satisfies SearchWorkerRequest)
    else
      controller.send({
        type: 'send',
        id: lease.id,
        command: { type: 'stop', slot: lease.slot },
      })
  }

  private refresh() {
    if (this.stopped) return
    const state = controller.state
    const slots = new Map<string, number>()
    if (state.local) {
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
    const peerCtx = {
      peers: state.peers,
      publicRoom: !!(state.cloud || state.room || state.community?.invite),
      maxPublicSlots: MAX_PUBLIC_SLOTS,
      queryTooLarge: this.queryTooLarge,
      slots,
      meters: this.meters,
      sizes: this.sizes,
      errors: this.errors,
      quarantined: this.quarantinedPeers,
      localId: LOCAL,
      makeMeter: () => new Meter(),
    }
    syncRemotePeers(peerCtx)
    for (const id of this.errors.keys())
      if (this.quarantinedPeers.has(id) || slots.has(id)) slots.delete(id)
      else this.errors.delete(id)
    if (!slots.has(LOCAL)) stopLocalGpu(this.sessionId)
    const busy = new Set<string>()
    for (const lease of this.ranges.active.values()) {
      if ((slots.get(lease.id) ?? 0) <= lease.slot) this.withdraw(lease)
      else busy.add(`${lease.id}/${lease.slot}`)
      if (state !== controller.state) return
    }
    pruneDepartedPeers(peerCtx, this.ranges.active.values())
    let workers = 0
    for (const [id, count] of slots) {
      workers += count
      for (let slot = 0; slot < count; slot++) {
        if (!busy.has(`${id}/${slot}`)) this.assign(id, slot)
        if (state !== controller.state) return
      }
    }
    updateTabSearch(this.tab, (s) => ({
      ...s,
      workerCount: workers,
      ...(workers ? {} : { rate: 0, rateSamples: [] }),
    }))
    this.publish()
  }

  private tick() {
    const expired = this.ranges.expired(performance.now())
    for (const lease of expired) this.quarantine(lease.id, 'No progress')
    if (expired.length) this.refresh()
    else this.publish()
  }

  private publish() {
    const guildRate = this.stopped ? 0 : this.community.publish('searching')
    const { byId, rate, waiting } = summarizeContributions(
      this.meters,
      this.ranges.active.values(),
      this.errors,
      this.stopped,
      guildRate
    )
    if (!this.stopped && tabSearch(this.tab)?.rate !== rate)
      updateTabSearch(this.tab, (state) => ({ ...state, rate }))
    $contributions.set({ sessionId: this.sessionId, byId, waiting })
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
    this.community.publish(status === 'completed' ? 'completed' : 'paused')
    clearInterval(this.timer)
    for (const lease of this.ranges.active.values()) this.withdraw(lease)
    const command = { type: 'stop' as const }
    for (const p of controller.state.peers)
      if (p.online) controller.send({ type: 'send', id: p.id, command })
    this.publish()
    updateTabSearch(this.tab, (s) =>
      settleRun({
        ...s,
        state: status,
        error,
        elapsed: performance.now() - s.startedAt,
      })
    )
  }
}
