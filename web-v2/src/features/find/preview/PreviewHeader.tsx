import {
  ArrowRightIcon,
  CheckCircleIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import type { SeedReport } from '../../../engine/types'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { ResultSteps } from '../../../shared/ui/ResultSteps'
import { hasSection } from '../../analyze/report/report-text'
import { CopySeedButton } from './CopySeedButton'
import { stepPreview } from './selection'

/** Keep the chosen trinket with the count, even in a partial match. */
function Summary({ report }: { report: SeedReport }) {
  const query = report.query
  const trinket = hasSection(report, 'trinketOffers')
    ? report.trinkets.offers.find(
        (offer) => offer.id === report.trinkets.selected
      )
    : undefined
  if (!query?.totalRequirements && !trinket) return null
  const timing = hasSection(report, 'trinketTiming')
    ? report.trinkets.timing
    : undefined
  const full = query?.matchedRequirements === query?.totalRequirements
  return (
    <div
      data-preview-summary
      className="text-muted-foreground flex flex-wrap items-center gap-x-4 gap-y-1 text-sm"
    >
      {query && query.totalRequirements > 0 ? (
        <span className="flex items-center gap-1.5 tabular-nums">
          {full ? (
            <CheckCircleIcon className="text-primary size-4" weight="fill" />
          ) : (
            <WarningCircleIcon className="text-warning size-4" weight="fill" />
          )}
          Matches {query.matchedRequirements} of {query.totalRequirements}{' '}
          {query.totalRequirements === 1 ? 'requirement' : 'requirements'}
        </span>
      ) : null}
      {trinket ? (
        <span className="flex items-center gap-1.5">
          <ItemSprite art={itemArt(trinket.spriteIndex)} size={16} />
          With {trinket.name}
          {timing ? ` +3 from floor ${timing.firstEffectiveDepth}` : null}
        </span>
      ) : null}
    </div>
  )
}

/** Keep the navigation in place when the seed or its report changes. */
export function PreviewHeader({
  code,
  index,
  total,
  report,
  onAnalyze,
}: {
  code: string
  index: number
  total: number
  report: SeedReport | null
  onAnalyze: () => void
}) {
  return (
    <header className="bg-card @container flex flex-col gap-2 border-b px-3 py-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <ResultSteps
          index={index}
          total={total}
          onStep={stepPreview}
          label="Previewed result"
        />
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="ml-auto pointer-coarse:h-10"
          onClick={onAnalyze}
        >
          Analyze seed
          <ArrowRightIcon
            data-icon="inline-end"
            className="hidden @sm:inline"
          />
        </Button>
      </div>
      <div className="flex items-center gap-2">
        <h2
          id="preview-seed-code"
          data-preview-seed
          aria-live="polite"
          aria-atomic="true"
          className="font-mono text-2xl font-semibold select-all @sm:font-pixel @sm:text-px-2 @sm:font-normal"
        >
          {code}
        </h2>
        <CopySeedButton
          key={code}
          code={code}
          className="text-muted-foreground pointer-coarse:size-10"
        />
      </div>
      {report ? <Summary report={report} /> : null}
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="sr-only focus-visible:not-sr-only"
        onClick={() => document.getElementById('selected-result')?.focus()}
      >
        Back to selected result
      </Button>
    </header>
  )
}
