import {
  ArrowLeftIcon,
  BinocularsIcon,
  LightningIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { PixelPause } from '@seed-seeker/design/spd/pixel-icons'
import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { useMemo, useRef } from 'react'
import type { QueryState } from '../../engine/types'
import { probabilityLabel } from '../../shared/format'
import { modifierKey } from '../../shared/keyboard'
import { usePublishedHeight } from '../../shared/ui/use-published-height'
import { controller } from '../environments/controller'
import {
  $communityBoost,
  $poolBoostStatus,
  setCommunityBoost,
} from '../environments/pool-boost'
import { hasRequirements, validateQuery } from '../query/validation'
import type { SearchStatus } from '../search/coordinator-state'
import { searchStore } from '../search/store'
import {
  resultsTabLabel,
  resultsTabsStore,
  searchingTabId,
  selectResultsTab,
} from '../search/tabs'
import { HistoryButtons } from './HistoryButtons'
import { showResults } from './navigation'
import { $analysis, $engineUnavailable, $starting } from './run'

/** The query's estimate: impossible with the engine's reasons, or its odds. */
function QueryEstimate({ blocked }: { blocked: string | undefined }) {
  const analysis = useStore($analysis)
  const unavailable = useStore($engineUnavailable)
  if (unavailable && !blocked)
    return (
      <p role="alert" className="text-destructive text-sm">
        Couldn’t load the engine. Check your connection and try again.
      </p>
    )
  if (analysis?.valid && analysis.impossible) {
    return (
      <Alert variant="destructive">
        <WarningCircleIcon />
        <AlertTitle>Impossible query</AlertTitle>
        <AlertDescription>
          {analysis.notes.length > 0 ? (
            <ul className="list-disc pl-4">
              {analysis.notes.map((note) => (
                <li key={note}>{note}</li>
              ))}
            </ul>
          ) : (
            'No seed can match this query.'
          )}
        </AlertDescription>
      </Alert>
    )
  }
  const message =
    blocked ??
    (analysis && !analysis.valid
      ? analysis.error
      : analysis
        ? probabilityLabel(analysis.probability)
        : 'Checking search…')
  return (
    <p
      className="text-muted-foreground text-balance text-sm"
      data-testid="query-estimate"
      role="status"
    >
      {message}
    </p>
  )
}

export function RunControls({
  query,
  status,
}: {
  query: QueryState
  status: SearchStatus | undefined
}) {
  const analysis = useStore($analysis)
  const starting = useStore($starting)
  const boost = useStore($communityBoost)
  const boostStatus = useStore($poolBoostStatus)
  const clustered = useStore(
    controller,
    (state) => state.status !== 'standalone'
  )
  const live = useStore(resultsTabsStore, searchingTabId)
  const active = useStore(resultsTabsStore, (state) => state.activeId)
  const hasResults = useStore(
    searchStore,
    (state) =>
      state.state !== 'idle' || state.matches.length > 0 || !!state.error
  )
  const running = status !== undefined
  const sticky = running || hasRequirements(query)
  const actions = useRef<HTMLDivElement>(null)
  usePublishedHeight(actions, '--find-actions-height', sticky)
  const validation = useMemo(() => validateQuery(query), [query])
  const impossible = Boolean(analysis?.valid && analysis.impossible)
  const unusable = analysis !== undefined && !analysis.valid
  const blocked = !hasRequirements(query)
    ? 'Choose an item or a preset to start.'
    : validation.errors[0]
  return (
    <div
      ref={actions}
      className={cn(
        'find-actions z-10 -mx-4 flex flex-col gap-1 border-t px-4 pt-1.5 pb-[max(0.75rem,env(safe-area-inset-bottom))] short-phone:pb-[max(0.5rem,env(safe-area-inset-bottom))] sm:-mx-7 sm:flex-row sm:items-center sm:gap-4 sm:px-7 sm:pt-4 sm:pb-6 laptop:pb-4',
        sticky ? 'sticky bottom-0' : 'relative'
      )}
    >
      <div className="flex max-h-[28svh] min-w-0 flex-1 sm:max-h-[36svh] items-center justify-between gap-1 overflow-y-auto">
        {live !== undefined && live !== active ? (
          <Button
            type="button"
            variant="link"
            size="sm"
            onClick={() => {
              selectResultsTab(live)
              showResults()
            }}
          >
            View search in {resultsTabLabel(live)}
          </Button>
        ) : (
          <QueryEstimate blocked={blocked} />
        )}
        {!running ? (
          <div className="flex shrink-0 items-center gap-1">
            <Button
              type="button"
              variant={!clustered && boost ? 'secondary' : 'ghost'}
              size="sm"
              disabled={clustered}
              className={cn(
                'h-6 gap-1 px-1.5 text-xs sm:h-7 sm:px-2',
                !clustered && boost ? 'text-primary' : 'text-muted-foreground'
              )}
              aria-label="Community boost"
              aria-pressed={!clustered && boost}
              title={
                clustered
                  ? 'Community boost is disabled while a cluster session is active'
                  : 'Opt in to share your search with always-on Seed Guild volunteers'
              }
              onClick={() => !clustered && setCommunityBoost(!boost)}
            >
              <LightningIcon
                weight={!clustered && boost ? 'fill' : 'regular'}
                className="size-3.5"
                aria-hidden
              />
              <span className="hidden sm:inline">Community boost</span>
              <span className="hidden min-[360px]:inline sm:hidden">Boost</span>
            </Button>
            <HistoryButtons />
          </div>
        ) : boostStatus.phase !== 'idle' ? (
          <span
            className="inline-flex shrink-0 items-center gap-1 text-xs text-primary tabular-nums"
            title={boostStatus.error}
          >
            <LightningIcon weight="fill" className="size-3.5" aria-hidden />
            {boostStatus.phase === 'active'
              ? `${boostStatus.helpers} pool`
              : boostStatus.phase === 'error'
                ? 'Pool offline'
                : 'Joining pool…'}
          </span>
        ) : null}
      </div>
      <div className="flex gap-2 sm:min-w-60">
        {hasResults ? (
          <Button
            type="button"
            variant="outline"
            size="lg"
            className="px-2.5"
            onClick={showResults}
          >
            <ArrowLeftIcon /> Results
          </Button>
        ) : null}
        <Button
          type="submit"
          size="lg"
          className={
            running
              ? 'flex-1'
              : 'search-button relative h-12 flex-1 font-pixel text-px-1 font-normal sm:min-w-52'
          }
          variant={running ? 'outline' : 'default'}
          disabled={
            running
              ? status === 'stopping'
              : starting || Boolean(blocked) || impossible || unusable
          }
          aria-keyshortcuts="Control+Enter Meta+Enter"
          title={
            running || hasRequirements(query)
              ? undefined
              : 'Choose an item or a floor filter first'
          }
        >
          {status === 'stopping' || starting ? (
            <Spinner />
          ) : running ? (
            <PixelPause className="size-4" />
          ) : (
            <BinocularsIcon weight="fill" className="size-5" />
          )}
          {starting
            ? 'Preparing…'
            : status === 'stopping'
              ? 'Pausing…'
              : running
                ? 'Pause search'
                : 'Find seeds'}
          {!running && !hasResults ? (
            <Kbd
              aria-hidden
              className="ml-2 hidden border-transparent bg-black/10 font-medium text-inherit shadow-none lg:inline-flex"
            >
              {modifierKey} ↵
            </Kbd>
          ) : null}
        </Button>
      </div>
    </div>
  )
}
