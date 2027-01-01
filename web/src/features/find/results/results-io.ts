import { $query, setQuery } from '../../../app/store/query'
import { getEngineInfo } from '../../../engine/wasm'
import { AppStore } from '../../../shared/store/persistent'
import { normalizedQuery } from '../../query/requirements/board'
import { loadImportedResults, searchStore } from '../../search/store'
import { activeResultsTabId, anySearchActive } from '../../search/tabs'
import { showResults, showSearchSetup } from '../navigation'
import {
  decodeResultsFileAsync,
  encodeResultsFileAsync,
  parsedSeedFromCodeAsync,
  RESULTS_FILE_NAME,
} from './results-file'
import { clearTab } from './UndoResults'

/** What the last import or export has to tell: a failure, or a caveat. */
export type ResultsNotice = {
  kind: 'error' | 'info'
  text: string
  tab?: number
  session?: number
  manual?: boolean
}

export const $resultsNotice = new AppStore<ResultsNotice | undefined>(undefined)

const fail = (error: unknown, manual = false) =>
  $resultsNotice.set({
    kind: 'error',
    text: error instanceof Error ? error.message : String(error),
    tab: activeResultsTabId(),
    session: searchStore.state.sessionId,
    manual,
  })

function downloadJson(text: string, filename: string): void {
  const url = URL.createObjectURL(
    new Blob([text], { type: 'application/json' })
  )
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  document.body.append(anchor)
  anchor.click()
  anchor.remove()
  URL.revokeObjectURL(url)
}

/**
 * Downloads the shown results with the query snapshot captured when they
 * were produced (at search start or import), never the live query.
 */
export async function exportResults(): Promise<void> {
  const { query, matches } = searchStore.state
  if (!query || matches.length === 0) {
    fail('Run a search first: there are no results to export yet.')
    return
  }
  try {
    const trinkets = matches.every(
      (match) => match.selectedTrinket !== undefined
    )
      ? matches.map((match) => match.selectedTrinket ?? null)
      : undefined
    downloadJson(
      await encodeResultsFileAsync(
        query,
        matches.map((match) => match.code),
        trinkets
      ),
      RESULTS_FILE_NAME
    )
    $resultsNotice.set(undefined)
  } catch (error) {
    fail(error)
  }
}

/**
 * Imports a results file, or a query copied with Copy JSON. The engine's
 * codec owns the size limit, the envelope rules, the query validation and
 * dedupe-and-cap, and words its own failures. A copied query replaces the
 * saved query only and leaves the results list to the search that made it.
 */
export async function importResults(
  readText: () => Promise<string>,
  manual = false
): Promise<void> {
  const tab = activeResultsTabId()
  const editor = $query.get()
  const initial = searchStore.state
  const assertUnchanged = () => {
    if (anySearchActive())
      throw new Error('A search is running. Pause it before importing results.')
    if (
      activeResultsTabId() !== tab ||
      $query.get() !== editor ||
      searchStore.state.sessionId !== initial.sessionId ||
      searchStore.state.matches !== initial.matches
    )
      throw new Error(
        'The search or results changed before the import finished. Try importing again.'
      )
  }
  try {
    // Safari requires the clipboard read to start during the user's click.
    const text = await readText()
    const decoded = await decodeResultsFileAsync(text)
    const { shpdVersion } = await getEngineInfo()
    // A read can outlive its tab, a query edit or even an entire scan.
    assertUnchanged()
    if (decoded.bareQuery) {
      $resultsNotice.set(undefined)
      setQuery(normalizedQuery(decoded.query))
      showSearchSetup()
      $resultsNotice.set({
        kind: 'info',
        tab,
        session: initial.sessionId,
        text: 'Search loaded. Select Find to run it.',
      })
      return
    }
    const parsedSeeds = await Promise.all(
      decoded.seeds.map((code) => parsedSeedFromCodeAsync(code))
    )
    assertUnchanged()
    $resultsNotice.set(undefined)
    const matches = parsedSeeds.map((parsed, index) => {
      const trinket = decoded.trinkets[index]
      return {
        ...parsed,
        ...(trinket !== undefined ? { selectedTrinket: trinket } : {}),
      }
    })
    setQuery(decoded.query)
    loadImportedResults(matches, decoded.queryDocument, decoded.dropped)
    showResults()
    if (
      decoded.shpdVersion !== undefined &&
      decoded.shpdVersion !== shpdVersion
    )
      $resultsNotice.set({
        kind: 'info',
        tab,
        session: initial.sessionId,
        text: `This JSON was made for Shattered Pixel Dungeon v${decoded.shpdVersion}; this app targets v${shpdVersion}. The seeds may generate differently.`,
      })
  } catch (error) {
    fail(error, manual)
  }
}

/** Imports the clipboard's text, explaining a clipboard that cannot be read. */
export function importClipboard(): Promise<void> {
  return importResults(async () => {
    if (!navigator.clipboard?.readText)
      throw new Error(
        'Clipboard access is unavailable. Open this page over HTTPS or import a JSON file.'
      )
    let text: string
    try {
      text = await navigator.clipboard.readText()
    } catch {
      throw new Error(
        'Could not read the clipboard. Allow clipboard access in your browser or import a JSON file.'
      )
    }
    if (!text.trim())
      throw new Error(
        'The clipboard has no text. Copy results JSON and try again.'
      )
    return text
  }, true)
}

/** Imports a picked file. */
export function importFile(file: File): Promise<void> {
  return importResults(() => file.text())
}

/** Clear drops the results, the retained pool and any import notice. */
export function discardResults(): void {
  clearTab()
  $resultsNotice.set(undefined)
}
