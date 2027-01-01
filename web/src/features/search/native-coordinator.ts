import { $query, setQuery } from '../../app/store/query'
import { $nativeHost, isNativeHost, nativeApi } from '../../engine/native-host'
import type { QueryDocument } from '../../engine/types'
import { showResults } from '../find/navigation'
import { fromQueryJson, toQueryJson } from '../query/query'
import {
  type CoordinatorState,
  initialCoordinatorState,
  isSearchActive,
  type TargetState,
} from './coordinator-state'
import { syncNativeGpuStatus } from './gpu'
import {
  buildNativeStartPayload,
  NATIVE_TOTAL_SEEDS,
  type NativeSearchSnapshot,
  onClearResults,
  projectNativeSnapshot,
} from './store'
import { activeResultsTabId, tabSearch, updateTabSearch } from './tabs'

export {
  buildNativeStartPayload,
  mapNativeSearchState,
  type NativeSearchSnapshot,
  type NativeStartPayload,
} from './store'

const ACTIVE_POLL_MS = 350
const IDLE_POLL_MS = 2_000

const hints = new Map<number, [number, number]>()
let tab: number | undefined
let sessionId: number | undefined
let loaded = 0
let timer: ReturnType<typeof setTimeout> | undefined
let polling = false
let inFlight = false
let starting = false
let cancelQueued = false
let gen = 0
let savedProb: number | null | undefined

export const getNativeResumeHint = (id: number) => hints.get(id)

const isHidden = () => typeof document !== 'undefined' && document.hidden

function resolveTab(): number {
  if (tab !== undefined && tabSearch(tab) !== undefined) return tab
  tab = activeResultsTabId()
  return tab
}

function isTrackedActive(): boolean {
  const cur = tab !== undefined ? tabSearch(tab) : undefined
  return cur !== undefined && isSearchActive(cur)
}

function syncGpu(s: NativeSearchSnapshot): void {
  if (s.gpuDetail) syncNativeGpuStatus(s.sessionId, s.gpuDetail)
  else if (s.gpu)
    syncNativeGpuStatus(s.sessionId, { state: s.gpu, reason: s.reason ?? null })
}

function applySnapshot(
  t: number,
  s: NativeSearchSnapshot,
  after = 0,
  opts: {
    reqSession?: number
    target?: TargetState
    prob?: number | null
    force?: boolean
  } = {}
) {
  const cur = tabSearch(t) ?? initialCoordinatorState(NATIVE_TOTAL_SEEDS)
  const same = sessionId === s.sessionId && cur.sessionId === s.sessionId
  const out = projectNativeSnapshot(cur, s, { ...opts, same, after, savedProb })
  if (out.hint === 'clear') hints.delete(s.sessionId)
  else if (out.hint) hints.set(s.sessionId, out.hint)
  loaded = out.loaded
  if (out.next) {
    tab = t
    sessionId = s.sessionId
    const next = out.next
    updateTabSearch(t, () => next)
  }
  syncGpu(s)
  return out
}

function schedulePoll(active: boolean): void {
  clearTimeout(timer)
  timer = undefined
  if (!polling || $nativeHost.state.status === 'unauthorized') return
  if (!active && isHidden()) return
  timer = setTimeout(
    () => void pollOnce(),
    active ? ACTIVE_POLL_MS : IDLE_POLL_MS
  )
}

const onVisibility = () => {
  if (!isHidden() && polling && !inFlight) void pollOnce()
}

async function pollOnce(): Promise<void> {
  if (inFlight || !polling || $nativeHost.state.status === 'unauthorized')
    return
  const wasActive = isTrackedActive()
  if (!wasActive && isHidden()) return
  inFlight = true
  const myGen = gen
  const reqSession = sessionId
  const after = reqSession !== undefined ? loaded : 0
  let nextActive = wasActive
  try {
    const body =
      reqSession !== undefined ? { sessionId: reqSession, after } : undefined
    const s = await nativeApi<NativeSearchSnapshot | null>('status', body)
    if (myGen !== gen) return
    if (!s) {
      sessionId = undefined
      loaded = 0
      nextActive = false
    } else {
      const res = applySnapshot(resolveTab(), s, after, { reqSession })
      nextActive = res.active
      if (res.newlyActive) {
        const decoded = fromQueryJson(JSON.stringify(s.query))
        if (toQueryJson($query.get()) !== toQueryJson(decoded))
          setQuery(decoded)
        showResults()
      }
    }
  } catch {
    if (myGen !== gen) return
    nextActive = isTrackedActive()
  } finally {
    inFlight = false
    if (myGen === gen) schedulePoll(nextActive)
  }
}

function stopPolling(): void {
  polling = false
  clearTimeout(timer)
  timer = undefined
  if (typeof document !== 'undefined')
    document.removeEventListener('visibilitychange', onVisibility)
}

/** Hydrates any host search and polls for updates across devices. */
export function hydrateNativeSearch(): () => void {
  stopPolling()
  polling = true
  tab = activeResultsTabId()
  if (typeof document !== 'undefined')
    document.addEventListener('visibilitychange', onVisibility)
  void pollOnce()
  return stopPolling
}

export async function startNativeSearch(
  t: number,
  query: QueryDocument,
  workers: number,
  prob: number | null | undefined,
  prev: CoordinatorState
): Promise<void> {
  if (starting) return
  starting = true
  cancelQueued = false
  const myGen = ++gen
  tab = t
  savedProb = prob
  const payload = buildNativeStartPayload(
    query,
    workers,
    prob,
    prev,
    hints.get(prev.sessionId)
  )
  updateTabSearch(t, (s) => ({
    ...s,
    state: 'running',
    filtering: false,
    error: undefined,
  }))
  try {
    const s = await nativeApi<NativeSearchSnapshot>('start', payload)
    if (myGen !== gen) return
    const { active } = applySnapshot(t, s, 0, {
      target: prev.target,
      prob,
      force: true,
    })
    if (cancelQueued) {
      starting = false
      cancelQueued = false
      void cancelNativeSearch()
      return
    }
    polling = true
    schedulePoll(active)
  } catch (e) {
    if (myGen !== gen) return
    const error = e instanceof Error ? e.message : String(e)
    updateTabSearch(t, () => ({ ...prev, filtering: false, error }))
    if (polling) schedulePoll(false)
  } finally {
    starting = false
  }
}

export async function cancelNativeSearch(): Promise<void> {
  if (starting) {
    cancelQueued = true
    return
  }
  const t = resolveTab()
  if (tabSearch(t)?.state === 'running')
    updateTabSearch(t, (s) => ({
      ...s,
      state: 'stopping',
      elapsed: Math.max(
        s.elapsed,
        s.startedAt > 0 ? performance.now() - s.startedAt : 0
      ),
    }))
  const myGen = ++gen
  try {
    const s = await nativeApi<NativeSearchSnapshot | null>('stop')
    if (myGen !== gen) return
    if (s) {
      const { active } = applySnapshot(t, s, 0, { force: true })
      polling = true
      schedulePoll(active)
    } else if (polling) schedulePoll(false)
  } catch {
    if (myGen === gen && polling) schedulePoll(true)
  }
}

export function clearNativeSearch(): void {
  gen++
  sessionId = undefined
  loaded = 0
  savedProb = undefined
  hints.clear()
  void nativeApi('clear').catch(() => {})
  if (polling) schedulePoll(false)
}

onClearResults(() => {
  if (isNativeHost()) clearNativeSearch()
})

/** Resets polling and cached session state between unit tests. */
export function resetNativeCoordinatorForTest(): void {
  stopPolling()
  tab = undefined
  sessionId = undefined
  loaded = 0
  inFlight = false
  starting = false
  cancelQueued = false
  gen++
  savedProb = undefined
  hints.clear()
}
