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
  private pool = new WorkerPool((workerId, message) =>
    this.onMessage(workerId, message)
  )
  private sessionId = 0
  private nextTraversalStart: number | undefined
  private cluster?: ClusterScan
  private poolBoost?: PoolBoostClient
  private boostSub?: { unsubscribe: () => void }
  private filterRestore: FilterRestore | undefined
  private runTab = activeResultsTabId()

  constructor(private readonly totalSeeds: number) {
    setResultsTotal(totalSeeds)
    // Restored tabs keep their session ids; new sessions must not reuse one.
    this.sessionId = latestSessionId()
  }

  private search = () =>
    tabSearch(this.runTab) ?? initialCoordinatorState(this.totalSeeds)

  private update = (change: (state: CoordinatorState) => CoordinatorState) =>
    updateTabSearch(this.runTab, change)

  /** Recheck retained seeds for the query, then scan for more. */
  start(
    query: QueryDocument,
    workerCount = Math.max(1, navigator.hardwareConcurrency ?? 4),
    probability?: number | null
  ) {
    if (
      controller.state.status === 'closed' ||
      searchingTabId(resultsTabsStore.state) !== undefined
    )
      return
    this.runTab = activeResultsTabId()
    const previous = this.search()
    this.sessionId = Math.max(this.sessionId, latestSessionId()) + 1
    const sessionId = this.sessionId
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
    this.update((state) => ({
      ...state,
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
      .catch((error: unknown) =>
        this.restoreAfterFilter(
          sessionId,
          error instanceof Error ? error.message : String(error)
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
    const sessionId = this.sessionId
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
    const current = this.search()
    if (current.state !== 'running' && current.state !== 'stopping') return
    this.stopBoost()
    if (current.filtering)
      return void this.restoreAfterFilter(current.sessionId)
    if (this.cluster)
      return void this.cluster.finish(
        runSaturated(current) ? 'completed' : 'cancelled'
      )
    const sessionId = current.sessionId
    this.pool.stop(sessionId)
    if (current.state === 'running') {
      this.update((state) => ({
        ...state,
        state: 'stopping',
        elapsed: performance.now() - state.startedAt,
      }))
    }
    window.setTimeout(() => {
      const state = this.search()
      if (state.sessionId === sessionId && state.state === 'stopping')
        this.update((stuck) =>
          settleRun({
            ...stuck,
            state: runSaturated(stuck) ? 'completed' : 'cancelled',
          })
        )
    }, STOP_ACK_TIMEOUT_MS)
  }

  private onMessage(workerId: number, message: ScanMessage) {
    if (message.type === 'filter:result' || message.type === 'filter:error')
      return void answerFilter(message)
    if (message.sessionId < 0)
      return void this.cluster?.localMessage(workerId, message)
    if (message.sessionId !== this.search().sessionId) return
    const now = performance.now()
    if (message.type === 'search:progress') {
      this.update((s) => applyProgress(s, { ...message, workerId, now }))
      if (runSaturated(this.search())) {
        this.stopBoost()
        this.pool.stop(message.sessionId)
      }
    } else if (message.type === 'search:error') {
      this.stopBoost()
      this.pool.stop(message.sessionId)
      this.update((s) => ({
        ...s,
        state: 'failed',
        error: message.error,
        elapsed: now - s.startedAt,
      }))
    } else {
      const kind = message.type === 'search:done' ? 'done' : 'stopped'
      const { sessionId, scanned } = message
      this.update((s) =>
        markWorkerDone(s, { sessionId, workerId, scanned, kind, now })
      )
      const st = this.search().state
      if (st !== 'running' && st !== 'stopping') this.stopBoost()
    }
  }
}
