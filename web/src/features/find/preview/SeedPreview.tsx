import { ArrowClockwiseIcon } from '@phosphor-icons/react'
import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { useStore } from '@tanstack/react-store'
import { memo, useEffect, useMemo, useRef } from 'react'
import type { QueryDocument, SeedReport } from '../../../engine/types'
import { ResultSteps } from '../../../shared/ui/ResultSteps'
import {
  ReportMapContext,
  type ReportMapRun,
  reportMapTargets,
} from '../../analyze/report/FloorMapButton'
import { prefersReducedMotion } from '../../analyze/report/hooks'
import { ItemDetailLayer } from '../../analyze/report/ItemDetail'
import { hideItemDetail } from '../../analyze/report/item-detail-store'
import { hasSection } from '../../analyze/report/report-text'
import { searchStore } from '../../search/store'
import { resultsTabsStore } from '../../search/tabs'
import { analyzeMatch } from '../run'
import { PreviewFloorNav } from './PreviewFloorNav'
import { PreviewFloors } from './PreviewFloors'
import { PreviewHeader } from './PreviewHeader'
import { matchedOutcomes, PreviewOutcomes } from './PreviewOutcomes'
import { previewFloors } from './preview-floors'
import {
  $previewPicks,
  listedMatches,
  matchTrinket,
  previewedMatch,
  stepPreview,
} from './selection'
import { previewRequest, usePreviewReport } from './use-preview-report'

/** The running search may update the list many times for this same report. */
const PreviewDetails = memo(function PreviewDetails({
  report,
  query,
}: {
  report: SeedReport
  query?: QueryDocument
}) {
  const scroll = useRef<HTMLDivElement>(null)
  const floors = previewFloors(report, query)
  const outcomes = matchedOutcomes(report)
  const ringGems = hasSection(report, 'ringGems') ? report.ringGems : undefined
  const mapRun: ReportMapRun = {
    seed: report.seed.code,
    challenges: query?.challenges ?? [],
    selectedTrinket: hasSection(report, 'trinketOffers')
      ? report.trinkets.selected
      : null,
    maps: reportMapTargets(report),
  }
  useEffect(() => hideItemDetail, [])

  function jump(depth: number) {
    const panel = scroll.current
    const target = panel?.querySelector<HTMLElement>(
      `[data-floor-depth="${depth}"]`
    )
    if (!panel || !target) return
    hideItemDetail()
    target.focus({ preventScroll: true })
    // scrollIntoView would also move the results list and the page.
    const offset =
      target.getBoundingClientRect().top - panel.getBoundingClientRect().top
    panel.scrollTo({
      top: panel.scrollTop + offset - 12,
      behavior: prefersReducedMotion() ? 'auto' : 'smooth',
    })
  }

  return (
    <ReportMapContext value={mapRun}>
      <PreviewFloorNav floors={floors} ringGems={ringGems} onJump={jump} />
      <div
        ref={scroll}
        data-seed-preview={report.seed.code}
        className="preview-body"
      >
        <PreviewOutcomes outcomes={outcomes} />
        <PreviewFloors report={report} floors={floors} />
        {!floors.length && !outcomes.length ? (
          <p className="text-muted-foreground p-4 text-sm">
            No floor highlights for this search. Choose Analyze seed to see all
            floors and maps.
          </p>
        ) : null}
      </div>
      <ItemDetailLayer />
    </ReportMapContext>
  )
})

/** The chosen result and its highlights, beside the result list. */
export function SeedPreview() {
  const matches = useStore(searchStore, (search) => search.matches)
  const query = useStore(searchStore, (search) => search.query)
  const tab = useStore(resultsTabsStore, (state) => state.activeId)
  const pick = useStore($previewPicks, (picks) => picks[tab])
  const listed = listedMatches(matches)
  const match = previewedMatch(listed, pick)
  const request = useMemo(
    () => match && previewRequest(match.code, query, matchTrinket(match)),
    [match, query]
  )
  const { report, error, retry } = usePreviewReport(request)
  if (!match) return null

  return (
    <aside
      id="seed-preview"
      tabIndex={-1}
      aria-label="Seed preview"
      aria-describedby="preview-seed-code"
      className="seed-preview @container focus-visible:outline-ring sticky min-w-0 self-start outline-none focus-visible:outline-2 focus-visible:-outline-offset-2"
      style={{
        top: 'var(--results-tabs-height, 3rem)',
        height: 'calc(100svh - var(--results-tabs-height, 3rem))',
      }}
    >
      <PreviewHeader
        code={match.code}
        report={report}
        onAnalyze={() => analyzeMatch(match)}
      />
      <ResultSteps
        index={listed.indexOf(match)}
        total={listed.length}
        onStep={stepPreview}
        label="Previewed result"
      />
      {report ? (
        <PreviewDetails key={match.code} report={report} query={query} />
      ) : error !== null ? (
        <div className="preview-body">
          <Alert variant="destructive">
            <AlertTitle>Preview failed</AlertTitle>
            <AlertDescription className="wrap-anywhere">
              <p>{error}</p>
              <Button type="button" size="sm" variant="outline" onClick={retry}>
                <ArrowClockwiseIcon data-icon="inline-start" />
                Try again
              </Button>
            </AlertDescription>
          </Alert>
        </div>
      ) : (
        <p
          role="status"
          className="preview-body text-muted-foreground flex items-start justify-center gap-2 text-sm"
        >
          <Spinner className="size-5" />
          Reading floors…
        </p>
      )}
    </aside>
  )
}
