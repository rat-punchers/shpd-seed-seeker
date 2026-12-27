import { WarningCircleIcon } from '@phosphor-icons/react'
import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { useEffect } from 'react'
import { hasOpenOverlay } from '../../shared/keyboard'
import { useMediaQuery } from '../../shared/ui/use-media-query'
import { typingOrModal } from '../analyze/navigation'
import { searchStore } from '../search/store'
import { resultsTabsStore } from '../search/tabs'
import { useSearchRunning } from '../search/use-search-running'
import { FinderForm } from './FinderForm'
import { $editingResults, showSearchSetup } from './navigation'
import { SeedPreview } from './preview/SeedPreview'
import { PREVIEW_MEDIA } from './preview/selection'
import { ResultsTabs } from './ResultsTabs'
import { ResultList } from './results/ResultList'
import { ResultQuery } from './results/ResultQuery'
import { ResultsActions, ResultsNotice } from './results/ResultsActions'
import { SearchStatusCard } from './SearchStatusCard'

export function FindWorkspace() {
  const idle = useStore(
    searchStore,
    (search) =>
      search.state === 'idle' && !search.matches.length && !search.error
  )
  const active = useStore(resultsTabsStore, (state) => state.activeId)
  const editing = useStore($editingResults) === active
  const running = useSearchRunning()
  const setup = idle || (editing && !running)

  useEffect(() => {
    if (setup || running) return
    function edit(event: KeyboardEvent) {
      if (
        event.key !== '/' ||
        event.defaultPrevented ||
        event.repeat ||
        event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        typingOrModal(event) ||
        hasOpenOverlay()
      )
        return
      event.preventDefault()
      showSearchSetup(true)
    }
    window.addEventListener('keydown', edit)
    return () => window.removeEventListener('keydown', edit)
  }, [setup, running])

  return (
    <ResultsTabs idle={idle} setup={setup}>
      {setup ? <FinderForm /> : <FindResults />}
    </ResultsTabs>
  )
}

/** Show progress at full width until there is a seed worth previewing. */
function FindResults() {
  const state = useStore(searchStore, (search) => search.state)
  const error = useStore(searchStore, (search) => search.error)
  const hasMatches = useStore(
    searchStore,
    (search) => search.matches.length > 0
  )
  const wide = useMediaQuery(PREVIEW_MEDIA)
  const preview = wide && hasMatches

  const results = (
    <div
      className={cn(
        'flex min-w-0 flex-col gap-3 p-4',
        preview
          ? 'px-3 xl:px-4'
          : 'mx-auto w-full max-w-2xl sm:p-6 max-lg:min-h-[calc(100svh-var(--results-tabs-height))]'
      )}
    >
      {state === 'idle' ? null : <SearchStatusCard />}
      {error ? (
        <Alert variant="destructive">
          <WarningCircleIcon />
          <AlertTitle>Search failed</AlertTitle>
          <AlertDescription className="wrap-anywhere">{error}</AlertDescription>
        </Alert>
      ) : null}
      {!hasMatches && state === 'running' ? (
        <p className="text-muted-foreground text-sm">
          Matching seeds will appear here as they are found.
        </p>
      ) : null}
      <ResultQuery />
      <ResultsActions />
      <ResultsNotice />
      {hasMatches ? <ResultList preview={preview} /> : null}
    </div>
  )
  if (!preview) return results
  return (
    <div className="grid grid-cols-[clamp(20rem,30vw,23rem)_minmax(0,1fr)] items-start">
      {results}
      <SeedPreview />
    </div>
  )
}
