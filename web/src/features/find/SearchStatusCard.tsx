import {
  DownloadSimpleIcon,
  SpinnerGapIcon,
  WarningCircleIcon,
  XIcon,
} from '@phosphor-icons/react'
import { regionOf } from '@seed-seeker/design/lib/regions'
import {
  PixelCheck,
  PixelPause,
  PixelPlay,
} from '@seed-seeker/design/spd/pixel-icons'
import { Button } from '@seed-seeker/design/ui/button'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { MAX_DEPTH } from '../query/query'
import {
  type CoordinatorState,
  isSearchActive,
  RESULT_CAP,
  runSaturated,
} from '../search/coordinator-state'
import { $gpuStatus, spedUpByGpu } from '../search/gpu'
import { canResume } from '../search/refine'
import { searchStatusNotes } from '../search/status'
import { searchStore } from '../search/store'
import { useSearchRunning } from '../search/use-search-running'
import { GpuNote } from './GpuSpeedup'
import { RunStats } from './results/RunStats'
import { $engineUnavailable, $starting, toggleSearch } from './run'

const plural = (count: number, word: string) =>
  `${count.toLocaleString()} ${word}${count === 1 ? '' : 's'}`

interface PlaybackProps {
  search: CoordinatorState
  resume: boolean
}

function statusCopy({ search, resume }: PlaybackProps) {
  switch (search.state) {
    case 'running':
      return {
        Icon: SpinnerGapIcon,
        label: search.filtering ? 'Verifying' : 'Searching',
      }
    case 'stopping':
      return {
        Icon: SpinnerGapIcon,
        label: runSaturated(search) ? 'Finishing' : 'Pausing',
      }
    case 'cancelled':
      return resume
        ? { Icon: PixelPause, label: 'Paused' }
        : { Icon: WarningCircleIcon, label: 'Interrupted' }
    case 'failed':
      return { Icon: WarningCircleIcon, label: 'Failed' }
    case 'imported':
      return { Icon: DownloadSimpleIcon, label: 'Imported' }
    default:
      return { Icon: PixelCheck, label: 'Completed' }
  }
}

function SearchPlayback({ search, resume }: PlaybackProps) {
  const locked = useSearchRunning()
  const starting = useStore($starting)
  const busy = search.state === 'stopping' || starting
  if (!isSearchActive(search) && !resume) return null
  const Icon = busy
    ? SpinnerGapIcon
    : resume
      ? PixelPlay
      : search.filtering
        ? XIcon
        : PixelPause
  const label = resume
    ? 'Resume search'
    : search.filtering
      ? 'Cancel verification'
      : 'Pause search'
  return (
    <Button
      type="button"
      variant={resume ? 'default' : 'outline'}
      className="h-10 gap-1.5 px-3 pointer-coarse:h-11 @lg:h-12 @lg:px-5 @lg:text-base"
      disabled={busy || (resume && locked)}
      aria-label={label}
      aria-keyshortcuts="Control+Enter Meta+Enter"
      title={
        resume && locked ? 'Pause the search in the other tab first' : label
      }
      onClick={() => void toggleSearch()}
    >
      <Icon className={cn('size-4', busy && 'animate-spin')} />
      {busy ? (
        starting ? (
          'Preparing…'
        ) : runSaturated(search) ? (
          'Finishing…'
        ) : (
          'Pausing…'
        )
      ) : search.filtering ? (
        'Cancel'
      ) : (
        <>
          {resume ? 'Resume' : 'Pause'}
          <span className="hidden @sm:inline"> search</span>
        </>
      )}
    </Button>
  )
}

function RunNotes({ search, resume }: PlaybackProps) {
  const count = search.matches.length
  const dropped = search.importedDropped ?? 0
  const unavailable = useStore($engineUnavailable)
  return (
    <>
      {search.state === 'imported' ? (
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
      ) : null}
      {search.state === 'completed' && !count ? (
        <p>
          No seeds matched this query in the searched range. Try a broader item
          category or fewer filters.
        </p>
      ) : null}
      {search.state === 'failed' && count > 0 ? (
        <p>These partial results are still available to analyze or export.</p>
      ) : null}
      {search.state === 'running' && !count && !search.filtering ? (
        <p>Matching seeds will appear here as they are found.</p>
      ) : null}
      {resume && !count ? <p>No matching seeds yet.</p> : null}
      {search.state === 'cancelled' && !resume ? (
        <p>
          Scan progress is unavailable. Choose Edit search to run the search
          again.
        </p>
      ) : null}
      {search.state === 'cancelled' && unavailable ? (
        <p className="text-destructive" role="alert">
          Couldn’t load the engine. Check your connection and try again.
        </p>
      ) : null}
      {searchStatusNotes(search).map((note) =>
        note.kind === 'refine' && !search.refined?.of ? null : (
          <p key={note.kind} className="text-xs">
            {note.text}
          </p>
        )
      )}
      {!isSearchActive(search) && count > RESULT_CAP ? (
        <p className="text-xs">
          {plural(count - RESULT_CAP, 'additional seed')} saved for refining.
        </p>
      ) : null}
    </>
  )
}

export function SearchStatusCard() {
  const search = useStore(searchStore)
  const spedUp = useStore($gpuStatus, (status) => spedUpByGpu(search, status))
  const running = isSearchActive(search)
  const playback = { search, resume: canResume(search) }
  const { Icon, label } = statusCopy(playback)
  const solo = !search.matches.length
  const limit = search.query?.max_depth ?? MAX_DEPTH
  const region = regionOf(limit)

  return (
    <section aria-label="Search status" className="run-panel">
      <div className="run-head region-scene dark" data-region={region.id}>
        <div>
          <div className="flex items-center gap-2 text-foreground">
            <Icon
              aria-hidden="true"
              className={cn(
                'size-5 text-primary @lg:size-7',
                running && 'animate-spin',
                search.state === 'cancelled' && 'text-foreground',
                search.state === 'failed' && 'text-destructive'
              )}
            />
            <span role="status" className="font-pixel text-px-1 @lg:text-px-2">
              {label}
            </span>
          </div>
          {solo && search.query && !search.filtering ? (
            <p className="mt-1 text-sm font-medium">
              Floors 1–{limit} · {region.name}
            </p>
          ) : null}
        </div>
        <SearchPlayback {...playback} />
      </div>
      <div className="run-body flex flex-col gap-3">
        {!search.filtering && search.state !== 'imported' ? (
          <RunStats search={search} />
        ) : null}
        <div className="space-y-1 text-muted-foreground text-sm empty:hidden">
          <RunNotes {...playback} />
        </div>
        {spedUp ? <GpuNote /> : null}
      </div>
    </section>
  )
}
