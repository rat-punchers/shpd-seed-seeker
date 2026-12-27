import { $mode } from '../../app/store/mode'
import { $query, $workerCount } from '../../app/store/query'
import type { AnalysisResult, ParsedSeed } from '../../engine/types'
import { analyzeQuery, getEngineInfo } from '../../engine/wasm'
import { hasOpenOverlay } from '../../shared/keyboard'
import { AppStore } from '../../shared/store/persistent'
import { requestAnalyze } from '../analyze/handoff'
import { typingOrModal } from '../analyze/navigation'
import { toQueryDocument, toQueryJson } from '../query/query'
import { hasRequirements, validateQuery } from '../query/validation'
import { SearchCoordinator } from '../search/coordinator'
import { searchStore } from '../search/store'
import { activeResultsTabId, anySearchActive } from '../search/tabs'
import { showResults } from './navigation'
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

/**
 * Starts a search for the saved query, or cancels the one running. A start
 * re-analyzes the query first, so a keyboard start during the debounce
 * checks the current query, never the last displayed estimate.
 */
export async function toggleSearch(): Promise<void> {
  if (anySearchActive()) {
    coordinator?.cancel()
    return
  }
  const query = $query.get()
  if ($starting.get() || !validateQuery(query).valid) return
  const tab = activeResultsTabId()
  const mode = $mode.get()
  $starting.set(true)
  try {
    const analysis = await refreshAnalysis()
    if (!analysis?.valid || analysis.impossible) return
    coordinator ??= new SearchCoordinator((await getEngineInfo()).totalSeeds)
    // The first download can take a while. Never start a different tab or
    // run an out-of-date query after the user has edited it.
    if (
      $query.get() !== query ||
      tab !== activeResultsTabId() ||
      $mode.get() !== mode
    )
      return
    coordinator.start(toQueryDocument(query), $workerCount.get())
    if (mode === 'find') showResults()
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

/** Ctrl/Cmd+Enter starts or cancels the search while Find is open. */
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

/** Leaving the page while a search runs asks first. */
function onBeforeUnload(event: BeforeUnloadEvent): void {
  if (anySearchActive()) event.preventDefault()
}

/** Estimate a real query on demand. The scan pool starts with the first run. */
export function initFind(): () => void {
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
  return () => {
    stopPreviewKeys()
    stopHistory()
    clearTimeout(timer)
    subscription.unsubscribe()
    modeSubscription.unsubscribe()
    window.removeEventListener('keydown', onKeyDown)
    window.removeEventListener('beforeunload', onBeforeUnload)
  }
}
