import { $mode } from '../../app/store/mode'
import { $query, $workerCount } from '../../app/store/query'
import { $nativeHost, isNativeHost } from '../../engine/native-host'
import type { AnalysisResult, ParsedSeed } from '../../engine/types'
import { analyzeQuery, getEngineInfo } from '../../engine/wasm'
import { hasOpenOverlay } from '../../shared/keyboard'
import { AppStore } from '../../shared/store/persistent'
import { requestAnalyze } from '../analyze/handoff'
import { typingOrModal } from '../analyze/navigation'
import { toQueryDocument, toQueryJson } from '../query/query'
import { hasRequirements, validateQuery } from '../query/validation'
import { SearchCoordinator } from '../search/coordinator'
import { syncNativeGpuFromInfo } from '../search/gpu-control'
import {
  cancelNativeSearch,
  hydrateNativeSearch,
} from '../search/native-coordinator'
import { canResume } from '../search/refine'
import { searchStore } from '../search/store'
import { activeResultsTabId, anySearchActive } from '../search/tabs'
import { $editingResults, showResults } from './navigation'
import { initPreviewKeys } from './preview/selection'
import { initQueryHistory } from './query-history'

/** The engine's estimate for the saved query, or none for an empty query. */
export const $analysis = new AppStore<AnalysisResult | undefined>(undefined)

/** How long the query must sit still before it is re-analyzed. */
const ANALYSIS_DEBOUNCE_MS = 250

let coordinator: SearchCoordinator | undefined
export const $starting = new AppStore(false)
export const $engineUnavailable = new AppStore(false)

let analysisRequest = 0
let timer: ReturnType<typeof setTimeout> | undefined

/** Analyzes the saved query now; a later call wins over an earlier one. */
export async function refreshAnalysis(): Promise<AnalysisResult | undefined> {
  clearTimeout(timer)
  const request = ++analysisRequest
  const query = $query.get()
  try {
    const result = hasRequirements(query)
      ? await analyzeQuery(toQueryJson(query))
      : undefined
    if (request === analysisRequest) {
      $analysis.set(result)
      $engineUnavailable.set(false)
    }
    return result
  } catch {
    if (request === analysisRequest) {
      $analysis.set(undefined)
      $engineUnavailable.set(true)
    }
    return undefined
  }
}

/** A paused tab owns its original query. The shared editor can contain
 * entirely different requirements, and resuming must not overwrite them. */
export async function toggleSearch(): Promise<void> {
  if (anySearchActive()) {
    if (isNativeHost()) {
      void cancelNativeSearch()
      return
    }
    coordinator?.cancel()
    return
  }
  const tab = activeResultsTabId()
  const mode = $mode.get()
  const editing = $editingResults.get()
  const search = searchStore.state
  const resume = editing !== tab && canResume(search)
  const query = $query.get()
  if ($starting.get() || (!resume && !validateQuery(query).valid)) return
  $starting.set(true)
  try {
    const analysis = resume
      ? await analyzeQuery(search.queryJson)
      : await refreshAnalysis()
    if (!analysis?.valid || analysis.impossible) return
    coordinator ??= new SearchCoordinator((await getEngineInfo()).totalSeeds)
    // Downloads can outlast a tab switch, an edit or a cleared search.
    if (
      (resume ? searchStore.state !== search : $query.get() !== query) ||
      tab !== activeResultsTabId() ||
      editing !== $editingResults.get() ||
      $mode.get() !== mode
    )
      return
    $engineUnavailable.set(false)
    coordinator.start(
      resume && search.query ? search.query : toQueryDocument(query),
      $workerCount.get(),
      analysis.probability
    )
    if (mode === 'find' && !resume) showResults()
  } catch {
    $engineUnavailable.set(true)
  } finally {
    $starting.set(false)
  }
}

/** Opens a search result in Analyze with the query and trinket that found it. */
export function analyzeMatch(match: ParsedSeed): void {
  const query = searchStore.state.query
  const trinket =
    match.selectedTrinket === null ? 'none' : match.selectedTrinket
  requestAnalyze({
    seed: match.code,
    results: activeResultsTabId(),
    ...(query ? { query } : {}),
    ...(trinket ? { trinket } : {}),
  })
}

/** Ctrl/Cmd+Enter starts, pauses or resumes the search while Find is open. */
function onKeyDown(event: KeyboardEvent): void {
  if (
    event.key !== 'Enter' ||
    event.defaultPrevented ||
    event.repeat ||
    event.isComposing ||
    !(event.metaKey || event.ctrlKey) ||
    $mode.get() !== 'find' ||
    hasOpenOverlay()
  )
    return
  if (event.altKey || event.shiftKey || typingOrModal(event)) return
  event.preventDefault()
  void toggleSearch()
}

/** Leaving the page while a search runs asks first, except on a native host. */
function onBeforeUnload(event: BeforeUnloadEvent): void {
  if (!isNativeHost() && anySearchActive()) event.preventDefault()
}

/** Estimate a real query on demand. The scan pool starts with the first run. */
export function initFind(): () => void {
  if (isNativeHost() && $nativeHost.state.info)
    syncNativeGpuFromInfo($nativeHost.state.info)
  const open = () => {
    clearTimeout(timer)
    if ($mode.get() === 'find') void refreshAnalysis()
  }
  open()
  const modeSubscription = $mode.subscribe(open)
  const subscription = $query.subscribe(() => {
    clearTimeout(timer)
    analysisRequest++
    $analysis.set(undefined)
    $engineUnavailable.set(false)
    if ($mode.get() !== 'find' || !hasRequirements($query.get())) return
    timer = setTimeout(() => {
      void refreshAnalysis()
    }, ANALYSIS_DEBOUNCE_MS)
  })
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('beforeunload', onBeforeUnload)
  const stopPreviewKeys = initPreviewKeys()
  const stopHistory = initQueryHistory()
  const stopNative = isNativeHost() ? hydrateNativeSearch() : undefined
  return () => {
    stopNative?.()
    stopPreviewKeys()
    stopHistory()
    clearTimeout(timer)
    subscription.unsubscribe()
    modeSubscription.unsubscribe()
    window.removeEventListener('keydown', onKeyDown)
    window.removeEventListener('beforeunload', onBeforeUnload)
  }
}
