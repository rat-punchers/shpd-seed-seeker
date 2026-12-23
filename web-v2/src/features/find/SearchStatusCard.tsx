import {
  CheckCircleIcon,
  DownloadSimpleIcon,
  PauseCircleIcon,
  SpinnerGapIcon,
  TrashIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Progress } from '@seed-seeker/design/ui/progress'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useState } from 'react'
import { $query } from '../../app/store/query'
import {
  compactNumber,
  estimateDuration,
  formatDuration,
  formatRate,
  probabilityLabel,
} from '../../shared/format'
import { toQueryJson } from '../query/query'
import {
  type CoordinatorState,
  canClearResults,
  isSearchActive,
  RESULT_CAP,
  runSaturated,
} from '../search/coordinator-state'
import { $gpuStatus, spedUpByGpu } from '../search/gpu'
import { searchStatusNotes } from '../search/status'
import { searchStore } from '../search/store'
import { GpuNote, GpuTag } from './GpuSpeedup'
import { discardResults } from './results/results-io'
import { $analysis } from './run'

const plural = (count: number, word: string) =>
  `${count.toLocaleString()} ${word}${count === 1 ? '' : 's'}`

function statusCopy(search: CoordinatorState) {
  switch (search.state) {
    case 'running':
      return {
        Icon: SpinnerGapIcon,
        label: search.filtering ? 'Verifying' : 'Searching',
      }
    case 'stopping':
      return {
        Icon: SpinnerGapIcon,
        label: runSaturated(search) ? 'Finishing' : 'Cancelling',
      }
    case 'cancelled':
      return { Icon: PauseCircleIcon, label: 'Cancelled' }
    case 'failed':
      return { Icon: WarningCircleIcon, label: 'Failed' }
    case 'imported':
      return { Icon: DownloadSimpleIcon, label: 'Imported' }
    default:
      return { Icon: CheckCircleIcon, label: 'Completed' }
  }
}

function Stat({
  label,
  value,
  tag,
}: {
  label: string
  value: string
  tag?: ReactNode
}) {
  return (
    <div className="flex flex-col">
      <dt className="text-muted-foreground flex items-center gap-1.5 text-xs">
        {label}
        {tag}
      </dt>
      <dd className="font-mono text-sm font-medium tabular-nums">{value}</dd>
    </div>
  )
}

/** Matches can pass the quota briefly as each worker finishes its batch. */
function matchTarget(search: CoordinatorState) {
  return search.sessionBaseline >= RESULT_CAP
    ? search.sessionBaseline + RESULT_CAP
    : RESULT_CAP
}

/** The estimate describes the query being scanned, never a later edit. */
function LiveStats({ search }: { search: CoordinatorState }) {
  const [now, setNow] = useState(() => performance.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(performance.now()), 1_000)
    return () => window.clearInterval(timer)
  }, [])
  const query = useStore($query, toQueryJson)
  const analysis = useStore($analysis)
  const spedUp = useStore($gpuStatus, (status) => spedUpByGpu(search, status))
  const probability =
    query === search.queryJson && analysis?.valid ? analysis.probability : null
  const wait =
    probability && probability > 0 && search.rate > 0
      ? 1_000 / (probability * search.rate)
      : undefined
  const elapsed = Math.max(search.elapsed, now - search.startedAt)
  const target = matchTarget(search)
  const count = search.matches.length
  return (
    <>
      {count > 0 ? (
        <Progress
          className="h-1.5"
          value={Math.min(100, (count / target) * 100)}
          aria-label="Matches toward this run’s result limit"
        />
      ) : null}
      <dl className="grid grid-cols-2 gap-x-3 gap-y-2 @sm:grid-cols-4">
        <Stat label="Tested" value={compactNumber(search.tested)} />
        <Stat
          label="Rate"
          value={search.rate > 0 ? formatRate(search.rate) : '—'}
          tag={spedUp ? <GpuTag /> : undefined}
        />
        <Stat label="Elapsed" value={formatDuration(elapsed)} />
        <Stat label="Avg. per match" value={estimateDuration(wait)} />
      </dl>
      {probability !== null ? (
        <p className="text-muted-foreground text-xs">
          {probabilityLabel(probability)}
        </p>
      ) : null}
    </>
  )
}

function RunSummary({ search }: { search: CoordinatorState }) {
  const count = search.matches.length
  const dropped = search.importedDropped ?? 0
  if (search.state === 'imported')
    return (
      <>
        <p>
          {count
            ? `${plural(count, 'seed')} loaded from a file.`
            : 'The imported file contained no seeds.'}
        </p>
        {dropped ? (
          <p className="text-warning">
            Skipped {dropped.toLocaleString()}{' '}
            {dropped === 1 ? 'entry' : 'entries'} due to duplicates or the{' '}
            {RESULT_CAP.toLocaleString()} seed limit.
          </p>
        ) : null}
      </>
    )

  return (
    <>
      <p title={`${search.tested.toLocaleString()} seeds tested`}>
        Tested {compactNumber(search.tested)} in{' '}
        {formatDuration(search.elapsed)}
      </p>
      {search.state === 'completed' && count === 0 ? (
        <p>
          No seeds matched this query in the searched range. Try a broader item
          category or fewer filters.
        </p>
      ) : null}
      {search.state === 'cancelled' ? (
        <p>Run the same search again to continue where you left off.</p>
      ) : null}
      {search.state === 'failed' && count > 0 ? (
        <p>These partial results are still available to analyze or export.</p>
      ) : null}
    </>
  )
}

export function SearchStatusCard() {
  const search = useStore(searchStore)
  const spedUp = useStore($gpuStatus, (status) => spedUpByGpu(search, status))
  const running = isSearchActive(search)
  const { Icon, label } = statusCopy(search)
  const notes = searchStatusNotes(search)
  const count = search.matches.length
  const target = matchTarget(search)

  return (
    <section
      aria-label="Search status"
      className="@container flex flex-col gap-1.5 py-1 text-sm"
    >
      <div className="flex flex-wrap items-center gap-2">
        <Icon
          aria-hidden="true"
          className={cn(
            'text-primary size-5',
            running && 'animate-spin',
            search.state === 'failed' && 'text-destructive'
          )}
        />
        <span role="status" className="font-pixel text-px-1">
          {label}
        </span>
        <span className="text-muted-foreground ml-auto text-xs tabular-nums">
          {running && !search.filtering && count < target
            ? `${count.toLocaleString()} of ${target.toLocaleString()} matches`
            : search.state !== 'imported'
              ? plural(count, 'seed')
              : null}
        </span>
        {!running ? (
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            className="text-muted-foreground hover:text-destructive -mr-1 pointer-coarse:size-9"
            aria-label="Clear results"
            title="Clear results so the next search starts from scratch"
            disabled={!canClearResults(search)}
            onClick={discardResults}
          >
            <TrashIcon />
          </Button>
        ) : null}
      </div>
      {running ? (
        search.filtering ? null : (
          <LiveStats search={search} />
        )
      ) : (
        <div className="text-muted-foreground flex flex-col gap-1">
          <RunSummary search={search} />
        </div>
      )}
      {notes.map((note) =>
        note.kind === 'refine' && !search.refined?.of ? null : (
          <p
            key={note.kind}
            className={
              note.kind === 'cap' ? 'text-muted-foreground' : undefined
            }
          >
            {note.text}
          </p>
        )
      )}
      {!running && count > RESULT_CAP ? (
        <p className="text-muted-foreground text-xs">
          {plural(count - RESULT_CAP, 'additional seed')} saved for refining.
        </p>
      ) : null}
      {spedUp ? <GpuNote /> : null}
    </section>
  )
}
