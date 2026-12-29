import {
  ArrowClockwiseIcon,
  ArrowLeftIcon,
  PencilSimpleIcon,
} from '@phosphor-icons/react'
import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { useStore } from '@tanstack/react-store'
import type { ReactNode } from 'react'
import { setMode } from '../../app/store/mode'
import type { ParsedSeed } from '../../engine/types'
import { ResultSteps } from '../../shared/ui/ResultSteps'
import { returnToResult } from '../find/navigation'
import { pickPreview } from '../find/preview/selection'
import { listedMatches } from '../search/coordinator-state'
import { resultsTabsStore, selectResultsTab } from '../search/tabs'
import { resultPosition, stepActiveResult } from './navigation'
import { SeedReportView } from './report/SeedReportView'
import { focusSeedField } from './seed-entry'
import { invalidDailyDate, isCompleteSeedInput } from './seed-input'
import {
  $seedInput,
  cancelReport,
  closeSession,
  openSeed,
  type SeedSession,
  selectTrinket,
  updateRunSettings,
} from './sessions'

const NO_MATCHES: ParsedSeed[] = []

/** "Result 3 of 120" with previous and next, when the tab shows a search result. */
function ResultNavigator({
  code,
  results,
}: {
  code: string
  results?: number
}) {
  const seeds = useStore(
    resultsTabsStore,
    (state) =>
      state.tabs.find((tab) => tab.id === results)?.search.matches ?? NO_MATCHES
  )
  const position = resultPosition(
    listedMatches(seeds).map((match) => match.code),
    code
  )
  if (!position || results === undefined) return null

  return (
    <div className="@container flex items-center justify-between gap-2">
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-label="Back to results"
        title="Back to results"
        className="text-muted-foreground h-10 px-2"
        onClick={() => {
          selectResultsTab(results)
          pickPreview(code)
          setMode('find')
          returnToResult()
        }}
      >
        <ArrowLeftIcon aria-hidden />
        <span className="hidden @sm:inline">Back to results</span>
      </Button>
      <ResultSteps
        label="Search results"
        index={position.index}
        total={position.total}
        onStep={stepActiveResult}
      />
    </div>
  )
}

/** Keep the replay on retries. A malformed link needs an edit instead. */
function Recovery({ session }: { session: SeedSession }) {
  const failed = session.status === 'error'
  const retryable =
    isCompleteSeedInput(session.seed) && !invalidDailyDate(session.seed)

  function edit() {
    $seedInput.set(session.seed)
    // A corrected code should not replay the failed link's settings again.
    closeSession(session.id)
    focusSeedField(true)
  }

  return (
    <Alert variant={failed ? 'destructive' : 'default'}>
      <AlertTitle>
        {failed ? 'Analysis failed' : 'Analysis cancelled'}
      </AlertTitle>
      <AlertDescription className="wrap-anywhere">
        {failed ? (session.error ?? 'Could not open this seed.') : null}
        <div className="mt-2 flex flex-wrap gap-2">
          {retryable ? (
            <Button
              type="button"
              variant="outline"
              onClick={() => void openSeed(session)}
            >
              <ArrowClockwiseIcon aria-hidden />
              Retry analysis
            </Button>
          ) : null}
          <Button type="button" variant="outline" onClick={edit}>
            <PencilSimpleIcon aria-hidden />
            Edit seed
          </Button>
        </div>
      </AlertDescription>
    </Alert>
  )
}

/** One tab's body: progress, a failure, or the report. */
export function SessionPane({ session }: { session: SeedSession }) {
  const loading = session.status === 'pending' || session.status === 'loading'
  const code = session.report?.seed.code ?? session.seed

  // A replay setting regenerates in place; the last report stays on screen.
  let body: ReactNode = null
  if (loading && !session.report) {
    body = (
      <div className="flex min-h-48 flex-col items-center justify-center gap-2 py-12">
        <Spinner className="text-muted-foreground size-6" />
        <p className="text-muted-foreground text-sm" role="status">
          Analyzing{' '}
          <span className="text-foreground wrap-anywhere font-mono">
            {session.seed}
          </span>
          …
        </p>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => cancelReport(session.id)}
        >
          Cancel analysis
        </Button>
      </div>
    )
  } else if (session.status === 'cancelled' || session.status === 'error') {
    body = <Recovery session={session} />
  } else if (session.report) {
    body = (
      <SeedReportView
        report={session.report}
        challenges={session.challenges}
        lorePages={session.lorePages}
        runSettings={{
          busy: loading,
          error: session.error,
          selectLorePages: (lorePages) =>
            void updateRunSettings(session.id, { lorePages }),
          selectChallenges: (challenges) =>
            void updateRunSettings(session.id, { challenges }),
        }}
        trinketChoice={{
          busy: loading,
          select: (trinket) => void selectTrinket(session.id, trinket),
        }}
      />
    )
  }

  return (
    <div className="flex flex-col gap-2">
      <ResultNavigator code={code} results={session.results} />
      {body}
    </div>
  )
}
