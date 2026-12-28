import { ArrowRightIcon, WarningCircleIcon } from '@phosphor-icons/react'
import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import { Button } from '@seed-seeker/design/ui/button'
import type { SeedReport } from '../../../engine/types'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { Brazier } from '../../../shared/ui/WorkspaceHeading'
import { hasSection } from '../../analyze/report/report-text'
import { CopySeedButton } from './CopySeedButton'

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
      className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-[#d6e4d5]"
    >
      {query && query.totalRequirements > 0 ? (
        <span
          className={
            full
              ? 'flex items-center gap-1.5 text-primary font-medium tabular-nums'
              : 'flex items-center gap-1.5 text-warning font-medium tabular-nums'
          }
        >
          {full ? (
            <PixelCheck className="size-4" />
          ) : (
            <WarningCircleIcon className="size-4" weight="fill" />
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
  report,
  onAnalyze,
}: {
  code: string
  report: SeedReport | null
  onAnalyze: () => void
}) {
  return (
    <header className="preview-banner dark">
      <Brazier />
      <div className="relative min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <h2
            id="preview-seed-code"
            data-preview-seed
            aria-live="polite"
            aria-atomic="true"
            className="font-pixel text-px-2 select-all"
          >
            {code}
          </h2>
          <CopySeedButton
            key={code}
            code={code}
            className="size-10 text-white/80 hover:bg-white/10 hover:text-white [&_svg]:size-5"
          />
        </div>
        {report ? <Summary report={report} /> : null}
      </div>
      <Button type="button" size="lg" onClick={onAnalyze}>
        Analyze seed
        <ArrowRightIcon weight="bold" />
      </Button>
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
