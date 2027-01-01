import type { ParsedSeed, QueryDocument } from '../../engine/types'
import { nextRate, type RateSample } from './rate'
import type { SeedRange } from './traversal'

export { calculateRate, type RateSample } from './rate'

export type SearchStatus =
  | 'idle'
  | 'running'
  | 'stopping'
  | 'completed'
  | 'cancelled'
  | 'failed'
  | 'imported'
export interface RefineSummary {
  kept: number
  of: number
}

/** Every loaded or discovered seed, retained until Clear. */
export interface TargetState {
  query: QueryDocument
  /** Every loaded or discovered seed, sorted by value. */
  matches: ParsedSeed[]
  sources?: Record<number, QueryDocument>
  /** Seeds that failed verification but matched on a fresh scan. Replay the
   * new recipe only for the traversal whose coverage depends on it. */
  rediscovered?: { queryJson: string; matches: Record<number, ParsedSeed> }
}
export interface CoordinatorState {
  sessionId: number
  state: SearchStatus
  tested: number
  /** Prefix covered before the current worker assignments. */
  testedBeforeResume?: number
  /** Seeds verified from the optional Seed Guild volunteer pool. */
  poolTested?: number
  poolRate?: number
  probability?: number | null
  total: number
  rate: number
  elapsed: number
  /** Sorted, unique discoveries, including those past the display cap. */
  matches: ParsedSeed[]
  capped: boolean
  /** Per-worker, per-segment scanned prefix lengths, aligned with
   * `segments`. */
  workerScanned: Record<number, number[]>
  completedWorkers: number
  workerCount: number
  startedAt: number
  rateSamples: RateSample[]
  /** Per-worker segment assignment of the active traversal, recorded so a
   * later refine can compute exactly which ranges remain unscanned. */
  segments: SeedRange[][]
  /** JSON of the query document these matches belong to. */
  queryJson: string
  /** Set while the current results came from refining a previous run. */
  refined?: RefineSummary
  /** Unique matches kept by the filter. Survivors count toward RESULT_CAP;
   * an already-full collection requests RESULT_CAP additional matches. */
  sessionBaseline: number
  /** True while a refine is re-verifying the previous results and no worker
   * has started scanning yet. */
  filtering: boolean
  error?: string
  /** The query that produced `matches` (captured at search start or import). */
  query?: QueryDocument
  /** Imported entries dropped as duplicates or beyond the result cap. */
  importedDropped?: number
  /** The session's Target, if one has been established. */
  target?: TargetState
}

export const RESULT_CAP = 1_024

/** Whether a search owns the state: running, or waiting for workers to stop. */
export const isSearchActive = (state: Pick<CoordinatorState, 'state'>) =>
  state.state === 'running' || state.state === 'stopping'

export const initialCoordinatorState = (total = 0): CoordinatorState => ({
  sessionId: 0,
  state: 'idle',
  tested: 0,
  total,
  rate: 0,
  elapsed: 0,
  matches: [],
  capped: false,
  workerScanned: {},
  completedWorkers: 0,
  workerCount: 0,
  startedAt: 0,
  rateSamples: [],
  segments: [],
  queryJson: '',
  filtering: false,
  sessionBaseline: 0,
})

/** A full retained list requests one more batch. A pause keeps the same goal. */
export function resultLimit(baseline: number): number {
  return baseline >= RESULT_CAP ? baseline + RESULT_CAP : RESULT_CAP
}

export function runSaturated(state: CoordinatorState): boolean {
  return state.matches.length >= resultLimit(state.sessionBaseline)
}

export const canClearResults = (state: CoordinatorState) =>
  !isSearchActive(state) &&
  (state.state !== 'idle' ||
    state.matches.length > 0 ||
    state.target !== undefined)

export function mergeMatches(
  existing: ParsedSeed[],
  incoming: ParsedSeed[],
  cap = RESULT_CAP
): { matches: ParsedSeed[]; capped: boolean } {
  // A resumed scan may rediscover survivors. Keep every distinct match
  // for later refinement, even past the display cap.
  const byValue = new Map<number, ParsedSeed>()
  for (const match of [...existing, ...incoming]) {
    if (!byValue.has(match.value)) byValue.set(match.value, match)
  }
  const unique = [...byValue.values()].sort(
    (left, right) => left.value - right.value
  )
  return { matches: unique, capped: unique.length >= cap }
}

/** Imports replace the current view and add their entries to the retained pool. */
export function importedResultsState(
  state: CoordinatorState,
  matches: ParsedSeed[],
  query: QueryDocument,
  dropped = 0
): CoordinatorState {
  return {
    ...initialCoordinatorState(state.total),
    sessionId: state.sessionId,
    state: 'imported',
    matches,
    capped: matches.length >= RESULT_CAP,
    query,
    importedDropped: dropped,
    target: retain(state.target, matches, query),
  }
}

function retain(
  pool: TargetState | undefined,
  matches: ParsedSeed[],
  query: QueryDocument
): TargetState {
  const sources = { ...pool?.sources }
  if (pool)
    for (const match of pool.matches) sources[match.value] ??= pool.query
  for (const match of matches) sources[match.value] ??= query
  return {
    query: pool?.query ?? query,
    matches: mergeMatches(pool?.matches ?? [], matches).matches,
    sources,
  }
}

/** Retain every discovery, including partial results from failed runs. */
export function settleRun(state: CoordinatorState): CoordinatorState {
  if (!state.query) return state
  // A final worker flush may finish the last range while Pause is pending.
  const exhausted = state.total > 0 && state.tested >= state.total
  const target = retain(state.target, state.matches, state.query)
  if (state.target?.rediscovered?.queryJson === state.queryJson)
    target.rediscovered = state.target.rediscovered
  return {
    ...state,
    state: state.state === 'cancelled' && exhausted ? 'completed' : state.state,
    target,
  }
}

const totalTested = (
  state: Pick<CoordinatorState, 'testedBeforeResume' | 'poolTested'>,
  workerScanned: Record<number, number[]>
) =>
  (state.testedBeforeResume ?? 0) +
  (state.poolTested ?? 0) +
  Object.values(workerScanned).reduce(
    (sum, scanned) => sum + scanned.reduce((s, value) => s + value, 0),
    0
  )

export interface ProgressUpdate {
  sessionId: number
  workerId: number
  scanned: number[]
  matches: ParsedSeed[]
  now: number
}

export function applyProgress(
  state: CoordinatorState,
  update: ProgressUpdate
): CoordinatorState {
  // Progress is also accepted while stopping: the final flush carries matches
  // and counts from the region recorded as scanned, which a refine relies on.
  if (
    update.sessionId !== state.sessionId ||
    (state.state !== 'running' &&
      state.state !== 'stopping' &&
      state.state !== 'failed')
  )
    return state
  const workerScanned = {
    ...state.workerScanned,
    [update.workerId]: update.scanned,
  }
  return recordProgress(
    { ...state, workerScanned },
    totalTested(state, workerScanned),
    update.matches,
    update.now
  )
}

export function recordProgress(
  state: CoordinatorState,
  tested: number,
  matches: ParsedSeed[],
  now: number,
  rate = nextRate(state, tested, now)
): CoordinatorState {
  const merged = mergeMatches(state.matches, matches)
  const saturated = runSaturated({ ...state, matches: merged.matches })
  const next = settleRun({
    ...state,
    tested,
    matches: merged.matches,
    capped: merged.capped,
    state: saturated && state.state === 'running' ? 'stopping' : state.state,
    elapsed: now - state.startedAt,
    ...rate,
  })
  const { target, queryJson } = state
  if (!state.query || !target || !next.target || !matches.length) return next
  // A survivor already has a working source. Only a newly confirmed seed
  // missing from this view needs a second recipe for the same seed value.
  if (target.matches.length === state.matches.length) return next
  const rejected = new Set(target.matches.map((seed) => seed.value))
  for (const seed of state.matches) rejected.delete(seed.value)
  const recovered = matches.filter((seed) => rejected.has(seed.value))
  if (!recovered.length) return next
  const recipes = { ...next.target.rediscovered?.matches }
  for (const seed of recovered) recipes[seed.value] = seed
  next.target.rediscovered = { queryJson, matches: recipes }
  return next
}

export interface WorkerTerminal {
  sessionId: number
  workerId: number
  scanned: number[]
  kind: 'done' | 'stopped'
  now: number
}

export function markWorkerDone(
  state: CoordinatorState,
  update: WorkerTerminal
): CoordinatorState {
  if (
    update.sessionId !== state.sessionId ||
    (state.state !== 'running' && state.state !== 'stopping')
  )
    return state
  const workerScanned = {
    ...state.workerScanned,
    [update.workerId]: update.scanned,
  }
  const completedWorkers = state.completedWorkers + 1
  const finished = completedWorkers >= state.workerCount
  return settleRun({
    ...state,
    workerScanned,
    tested: totalTested(state, workerScanned),
    completedWorkers,
    state: finished
      ? state.state === 'stopping' && !runSaturated(state)
        ? 'cancelled'
        : 'completed'
      : state.state,
    elapsed: update.now - state.startedAt,
  })
}

/** Refine keeps the full pool, while Find and Analyze navigate the same list. */
export const listedMatches = (matches: readonly ParsedSeed[]) =>
  matches.slice(0, RESULT_CAP)
