import { isNativeHost } from '../../engine/native-host'
import type { QueryDocument } from '../../engine/types'
import { ClusterScan } from '../environments/cluster-scan'
import { controller } from '../environments/controller'
import {
  type PoolBoostClient,
  startPoolBoostIfEnabled,
  stopPoolBoost,
} from '../environments/pool-boost'
import {
  applyProgress,
  type CoordinatorState,
  initialCoordinatorState,
  markWorkerDone,
  type RefineSummary,
  runSaturated,
  type SearchStatus,
  settleRun,
} from './coordinator-state'
import { answerFilter } from './filter'
import { beginGpuSession } from './gpu-control'
import { cancelNativeSearch, startNativeSearch } from './native-coordinator'
import { type ScanMessage, WorkerPool } from './pool'
import {
  canResume,
  distributeSegments,
  remainingSegments,
  resumedRunState,
  segmentsLength,
} from './refine'
import {
  activeResultsTabId,
  latestSessionId,
  resultsTabsStore,
  searchingTabId,
  setResultsTotal,
  tabSearch,
  updateTabSearch,
} from './tabs'
import {
  advanceTraversalStart,
  partitionRotated,
  randomTraversalStart,
  type SeedRange,
} from './traversal'
import { verifyRetained } from './verify'

export { clearResults, loadImportedResults, searchStore } from './store'

const STOP_ACK_TIMEOUT_MS = 2_000
type FilterRestore = {
  sessionId: number
  state: SearchStatus
  refined?: RefineSummary
}

/** Runs searches on a pool of scan workers and any paired helpers. */
export class SearchCoordinator {
  private pool = new WorkerPool((id, msg) => this.onMessage(id, msg))
  private sessionId = 0
  private nextTraversalStart: number | undefined
  private cluster?: ClusterScan
  private poolBoost?: PoolBoostClient
  private boostSub?: { unsubscribe: () => void }
  private filterRestore: FilterRestore | undefined
  private runTab = activeResultsTabId()

  constructor(private readonly totalSeeds: number) {
    setResultsTotal(totalSeeds)
    this.sessionId = latestSessionId()
  }

  private search = () =>
    tabSearch(this.runTab) ?? initialCoordinatorState(this.totalSeeds)
  private update = (fn: (s: CoordinatorState) => CoordinatorState) =>
    updateTabSearch(this.runTab, fn)

  /** Recheck retained seeds for the query, then scan for more. */
  start(
    query: QueryDocument,
    workerCount = Math.max(1, navigator.hardwareConcurrency ?? 4),
    probability?: number | null
  ) {
    if (searchingTabId(resultsTabsStore.state) !== undefined) return
    this.runTab = activeResultsTabId()
    const previous = this.search()
    if (isNativeHost()) {
      void startNativeSearch(
        this.runTab,
        query,
        workerCount,
        probability,
        previous
      )
      return
    }
    if (controller.state.status === 'closed') return
    this.sessionId = Math.max(this.sessionId, latestSessionId()) + 1
    const { sessionId } = this
    const pooled = previous.target?.matches.length ?? 0
    const queryJson = JSON.stringify(query)
    const sameQuery =
      previous.queryJson === queryJson &&
      (previous.state === 'completed' || canResume(previous))
    const remainder = sameQuery
      ? remainingSegments(previous.segments, previous.workerScanned)
      : partitionRotated(this.totalSeeds, 1, this.claimTraversalStart()).flat()
    this.cluster = undefined
    this.stopBoost(true)
    this.filterRestore = {
      sessionId,
      state: previous.state,
      refined: previous.refined,
    }
    this.update((s) => ({
      ...s,
      sessionId,
      state: 'running',
      filtering: true,
      refined: { kept: 0, of: pooled },
      error: undefined,
    }))
    if (controller.state.status === 'standalone')
      beginGpuSession(sessionId, queryJson)
    void verifyRetained(
      this.pool,
      previous,
      query,
      queryJson,
      workerCount,
      sameQuery
    )
      .then((kept) => {
        if (this.filterRestore?.sessionId !== sessionId) return
        if (controller.get().status === 'closed')
          return this.restoreAfterFilter(sessionId)
        const paused =
          sameQuery && previous.state === 'cancelled' ? previous : undefined
        const run = resumedRunState(
          query,
          remainder,
          kept,
          pooled,
          paused,
          probability
        )
        this.beginResumedScan(queryJson, remainder, run, workerCount)
        this.filterRestore = undefined
      })
      .catch((e: unknown) =>
        this.restoreAfterFilter(
          sessionId,
          e instanceof Error ? e.message : String(e)
        )
      )
  }

  private restoreAfterFilter(sessionId: number, error?: string) {
    const r = this.filterRestore
    if (r?.sessionId !== sessionId) return
    this.filterRestore = undefined
    this.update((s) => ({
      ...s,
      state: r.state,
      filtering: false,
      refined: r.refined,
      error,
    }))
    this.stopBoost()
  }

  private beginResumedScan(
    queryJson: string,
    remainder: SeedRange[],
    run: Partial<CoordinatorState>,
    workerCount: number
  ) {
    const { sessionId } = this
    if (!segmentsLength(remainder))
      return this.update((s) =>
        settleRun({
          ...s,
          ...run,
          state: 'completed',
          workerCount: 0,
          segments: [remainder],
        })
      )
    workerCount = Math.max(1, Math.floor(workerCount) || 1)
    const clustered = controller.state.status !== 'standalone'
    if (!clustered) this.pool.ensure(workerCount)
    const segments = clustered
      ? [remainder]
      : distributeSegments(remainder, workerCount)
    this.update((s) => ({
      ...s,
      ...run,
      state: 'running',
      workerCount,
      segments,
    }))
    if (clustered) {
      this.cluster = new ClusterScan(
        this.runTab,
        sessionId,
        queryJson,
        remainder,
        this.pool,
        workerCount,
        run.probability
      )
      return
    }
    this.poolBoost = startPoolBoostIfEnabled(
      this.runTab,
      sessionId,
      queryJson,
      remainder[0]?.startSeed ?? 0,
      run.probability,
      () => this.cancel()
    )
    if (this.poolBoost)
      this.boostSub = controller.subscribe(({ status }) => {
        if (status !== 'standalone') this.stopBoost()
      })
    this.pool.start(queryJson, segments, sessionId)
  }

  private stopBoost(searching = false) {
    this.boostSub?.unsubscribe()
    this.boostSub = undefined
    stopPoolBoost(this.poolBoost, searching)
    this.poolBoost = undefined
  }

  private claimTraversalStart(): number {
    const cur = this.nextTraversalStart ?? randomTraversalStart(this.totalSeeds)
    this.nextTraversalStart = advanceTraversalStart(cur, this.totalSeeds)
    return cur
  }

  cancel() {
    if (isNativeHost()) return void cancelNativeSearch()
    const cur = this.search()
    if (cur.state !== 'running' && cur.state !== 'stopping') return
    this.stopBoost()
    if (cur.filtering) return void this.restoreAfterFilter(cur.sessionId)
    const terminal = (s: CoordinatorState) =>
      runSaturated(s) ? 'completed' : 'cancelled'
    if (this.cluster) return void this.cluster.finish(terminal(cur))
    const { sessionId } = cur
    this.pool.stop(sessionId)
    if (cur.state === 'running')
      this.update((s) => ({
        ...s,
        state: 'stopping',
        elapsed: performance.now() - s.startedAt,
      }))
    window.setTimeout(() => {
      const state = this.search()
      if (state.sessionId === sessionId && state.state === 'stopping')
        this.update((s) => settleRun({ ...s, state: terminal(s) }))
    }, STOP_ACK_TIMEOUT_MS)
  }

  private onMessage(workerId: number, msg: ScanMessage) {
    if (msg.type === 'filter:result' || msg.type === 'filter:error')
      return void answerFilter(msg)
    if (msg.sessionId < 0) return void this.cluster?.localMessage(workerId, msg)
    if (msg.sessionId !== this.search().sessionId) return
    const now = performance.now()
    if (msg.type === 'search:progress') {
      this.update((s) => applyProgress(s, { ...msg, workerId, now }))
      if (runSaturated(this.search())) {
        this.stopBoost()
        this.pool.stop(msg.sessionId)
      }
      return
    }
    if (msg.type === 'search:error') {
      this.stopBoost()
      this.pool.stop(msg.sessionId)
      this.update((s) => ({
        ...s,
        state: 'failed',
        error: msg.error,
        elapsed: now - s.startedAt,
      }))
      return
    }
    const kind = msg.type === 'search:done' ? 'done' : 'stopped'
    this.update((s) => markWorkerDone(s, { ...msg, workerId, kind, now }))
    const st = this.search().state
    if (st !== 'running' && st !== 'stopping') this.stopBoost()
  }
}
