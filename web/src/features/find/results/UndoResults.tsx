import { ArrowCounterClockwiseIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { AppStore } from '../../../shared/store/persistent'
import {
  type CoordinatorState,
  canClearResults,
} from '../../search/coordinator-state'
import { clearResults, searchStore } from '../../search/store'
import {
  activeResultsTabId,
  closeResultsTab,
  MAX_RESULTS_TABS,
  type ResultsTab,
  restoreResultsTab,
  resultsTabLabel,
  resultsTabsStore,
  selectResultsTab,
  updateTabSearch,
} from '../../search/tabs'
import { $editingResults } from '../navigation'

type Removed =
  | { kind: 'closed'; tab: ResultsTab; index: number }
  | { kind: 'cleared'; tab: ResultsTab; empty: CoordinatorState }

const $removed = new AppStore<Removed | undefined>(undefined)
let timeout: ReturnType<typeof setTimeout> | undefined

// Hold at most one previous run, in memory only.
function remember(removed?: Removed) {
  clearTimeout(timeout)
  $removed.set(removed)
  if (removed) timeout = setTimeout(() => remember(), 15_000)
}

export function closeTab(id: number) {
  const { tabs } = resultsTabsStore.state
  const index = tabs.findIndex((entry) => entry.id === id)
  const tab = tabs[index]
  if (!tab || tabs.length < 2) return
  if ($editingResults.get() === id) $editingResults.set(undefined)
  closeResultsTab(id)
  if (canClearResults(tab.search)) remember({ kind: 'closed', tab, index })
}

export function clearTab() {
  if (!canClearResults(searchStore.state)) return
  const tab = { id: activeResultsTabId(), search: searchStore.state }
  clearResults()
  requestAnimationFrame(() => document.getElementById('undo-results')?.focus())
  remember({ kind: 'cleared', tab, empty: searchStore.state })
}

/** Never overwrite another search, even when the user cleared a different tab. */
export function UndoResults() {
  const removed = useStore($removed)
  const available = useStore(resultsTabsStore, ({ tabs }) => {
    if (!removed) return false
    const entry = tabs.find((tab) => tab.id === removed.tab.id)
    return removed.kind === 'closed'
      ? !entry && tabs.length < MAX_RESULTS_TABS
      : entry?.search === removed.empty
  })
  if (!removed || !available) return null
  const { tab } = removed

  function dismiss() {
    remember()
    requestAnimationFrame(() => {
      const tab = document.querySelector<HTMLElement>(
        '#find-results [role="tab"][aria-selected="true"]'
      )
      const target = tab ?? document.getElementById('search-setup')
      target?.focus({ preventScroll: true })
    })
  }

  function restore() {
    if (removed?.kind === 'closed') {
      restoreResultsTab(tab, removed.index)
    } else if (removed) {
      updateTabSearch(tab.id, (current) =>
        current === removed.empty ? tab.search : current
      )
      selectResultsTab(tab.id)
    }
    $editingResults.set(undefined)
    dismiss()
  }

  return (
    <div className="results-undo bg-accent text-accent-foreground flex items-center gap-2 border-b border-primary/25 px-4 py-1.5">
      <span role="status" className="min-w-0 flex-1 text-sm">
        {resultsTabLabel(tab.id)} {removed.kind}.
      </span>
      <Button
        id="undo-results"
        type="button"
        variant="outline"
        size="sm"
        onClick={restore}
      >
        <ArrowCounterClockwiseIcon />
        Undo
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label="Dismiss undo"
        onClick={dismiss}
      >
        <XIcon />
      </Button>
    </div>
  )
}
