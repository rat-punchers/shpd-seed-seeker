import { Store } from '@tanstack/store'
import {
  isNativeHost,
  nativeApi,
  nativeHostWorkers,
} from '../../engine/native-host'
import type { ParsedSeed, QueryDocument } from '../../engine/types'
import {
  type CoordinatorState,
  canClearResults,
  importedResultsState,
  initialCoordinatorState,
  isSearchActive,
  mergeMatches,
  type SearchStatus,
  settleRun,
  type TargetState,
} from './coordinator-state'
import type { NativeGpuDetail } from './gpu'

export const NATIVE_TOTAL_SEEDS = 5_429_503_678_976

const NATIVE_STATE_MAP: Record<string, SearchStatus> = {
  Searching: 'running',
  Stopping: 'stopping',
  Complete: 'completed',
  Stopped: 'cancelled',
  Failed: 'failed',
}

export interface NativeSearchSnapshot {
  sessionId: number
  state: string
  query: QueryDocument
  tested: number
  total?: number
  rate?: number
  elapsedMs?: number
  elapsed?: number
  results?: ParsedSeed[]
  matches?: ParsedSeed[]
  incremental?: boolean
  resultCount?: number
  probability?: number | null
  error?: string | null
  workers?: number
  resumeHint?: [number, number] | null
  gpuDetail?: NativeGpuDetail | null
  gpu?: string
  reason?: string | null
}

export interface NativeStartPayload {
  query: QueryDocument
  workers: number
  resumeFrom?: number
  scanLen?: number
  retained?: ParsedSeed[]
  baseQuery?: QueryDocument
  probability?: number | null
  initialTested?: number
  initialElapsedMs?: number
}

export interface SnapshotProjectOpts {
  same: boolean
  after: number
  reqSession?: number
  target?: TargetState
  prob?: number | null
  savedProb?: number | null
  force?: boolean
}

export interface ProjectedSnapshot {
  next?: CoordinatorState
  active: boolean
  newlyActive: boolean
  loaded: number
  hint?: [number, number] | 'clear'
}

/** The one search run: its progress, its matches and the retained seed pool. */
export const searchStore = new Store<CoordinatorState>(
  initialCoordinatorState()
)

let onClear: (() => void) | undefined

/** Registers a cleanup hook invoked when results are cleared. */
export function onClearResults(handler: () => void): void {
  onClear = handler
}

/** Imports add to the retained pool and display the imported matches. */
export function loadImportedResults(
  matches: ParsedSeed[],
  query: QueryDocument,
  dropped = 0
): void {
  searchStore.setState((state) =>
    importedResultsState(state, matches, query, dropped)
  )
}

/** Clear is the only action that discards the retained seed pool. */
export function clearResults(): void {
  if (!canClearResults(searchStore.state)) return
  searchStore.setState((state) => ({
    ...initialCoordinatorState(state.total),
    sessionId: state.sessionId,
  }))
  if (isNativeHost()) {
    if (onClear) onClear()
    else void nativeApi('clear').catch(() => {})
  }
}

export const mapNativeSearchState = (state: string): SearchStatus =>
  NATIVE_STATE_MAP[state] ?? 'failed'

export function buildNativeStartPayload(
  query: QueryDocument,
  workerCount: number,
  probability: number | null | undefined,
  prev: CoordinatorState,
  hint?: [number, number]
): NativeStartPayload {
  const base: NativeStartPayload = {
    query,
    workers: Math.max(1, Math.floor(workerCount) || 1),
    probability,
  }
  const same =
    prev.queryJson === JSON.stringify(query) &&
    (prev.state === 'completed' || prev.state === 'cancelled')
  if (same && hint && hint[0] >= 0 && hint[1] > 0)
    return {
      ...base,
      resumeFrom: hint[0],
      scanLen: hint[1],
      retained: prev.matches,
      baseQuery: prev.query,
      initialTested: Math.max(0, Math.round(prev.tested)),
      initialElapsedMs: Math.max(0, Math.round(prev.elapsed)),
    }
  if (!same && prev.target?.matches.length)
    return {
      ...base,
      retained: prev.target.matches,
      baseQuery: prev.target.query,
    }
  return base
}

const isSeed = (e: unknown): e is ParsedSeed =>
  typeof e === 'object' &&
  e !== null &&
  !Array.isArray(e) &&
  typeof (e as ParsedSeed).code === 'string' &&
  typeof (e as ParsedSeed).value === 'number'

const snapshotSeeds = (s: NativeSearchSnapshot): ParsedSeed[] =>
  (Array.isArray(s.results)
    ? s.results
    : Array.isArray(s.matches)
      ? s.matches
      : []
  ).filter(isSeed)

/** Projects a native `/api/status` or `/api/start` snapshot onto CoordinatorState. */
export function projectNativeSnapshot(
  cur: CoordinatorState,
  s: NativeSearchSnapshot,
  opts: SnapshotProjectOpts
): ProjectedSnapshot {
  const state = mapNativeSearchState(s.state)
  const active = state === 'running' || state === 'stopping'
  const { same, after } = opts
  const incoming = snapshotSeeds(s)
  const inc =
    s.incremental !== undefined
      ? s.incremental && same
      : opts.reqSession === s.sessionId && after > 0 && same
  const merged = mergeMatches(inc ? cur.matches : [], incoming)
  const loaded =
    s.resultCount ?? (inc ? after + incoming.length : incoming.length)
  const hint: [number, number] | 'clear' | undefined =
    s.resumeHint === undefined
      ? undefined
      : Array.isArray(s.resumeHint) &&
          s.resumeHint[0] >= 0 &&
          s.resumeHint[1] > 0
        ? [s.resumeHint[0], s.resumeHint[1]]
        : 'clear'
  const coverage =
    hint === undefined
      ? same
        ? { segments: cur.segments, workerScanned: cur.workerScanned }
        : { segments: [], workerScanned: {} }
      : hint === 'clear'
        ? { segments: [], workerScanned: {} }
        : {
            segments: [
              [{ startSeed: hint[0], endSeedExclusive: hint[0] + hint[1] }],
            ],
            workerScanned: { 0: [0] },
          }
  const error = s.error ?? undefined
  if (
    !opts.force &&
    same &&
    !active &&
    state === cur.state &&
    s.tested === cur.tested &&
    !incoming.length &&
    error === cur.error
  )
    return { active, newlyActive: false, loaded, hint }
  const now = performance.now()
  const total = s.total ?? (cur.total || NATIVE_TOTAL_SEEDS)
  const elapsed =
    s.elapsedMs ??
    (s.elapsed !== undefined ? s.elapsed * 1_000 : same ? cur.elapsed : 0)
  const rate = !active
    ? 0
    : s.rate || (elapsed > 0 && s.tested > 0 ? (s.tested * 1_000) / elapsed : 0)
  const prob =
    s.probability !== undefined
      ? s.probability
      : (opts.prob ?? (same ? cur.probability : opts.savedProb))
  const next = settleRun({
    ...(same ? cur : initialCoordinatorState(total)),
    ...coverage,
    sessionId: s.sessionId,
    state,
    query: s.query,
    queryJson: JSON.stringify(s.query),
    tested: s.tested,
    total,
    elapsed,
    startedAt: now - elapsed,
    rate,
    rateSamples: [],
    matches: merged.matches,
    capped: merged.capped,
    workerCount: s.workers ?? (same ? cur.workerCount : nativeHostWorkers()),
    probability: prob,
    filtering: false,
    error,
    target: opts.target ?? (same ? cur.target : undefined),
  })
  return {
    next,
    active,
    newlyActive: active && (!isSearchActive(cur) || !same),
    loaded,
    hint,
  }
}
