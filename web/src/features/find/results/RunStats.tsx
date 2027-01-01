import { UsersThreeIcon } from '@phosphor-icons/react'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useState } from 'react'
import {
  compactNumber,
  estimateDuration,
  formatDuration,
  formatRate,
  formatRateNumber,
  probabilityLabel,
} from '../../../shared/format'
import { $contributions, LOCAL } from '../../environments/controller'
import { $poolBoostStatus } from '../../environments/pool-boost-state'
import {
  type CoordinatorState,
  isSearchActive,
} from '../../search/coordinator-state'
import { $gpuStatus, spedUpByGpu } from '../../search/gpu'
import { GpuTag } from '../GpuSpeedup'

function Stat({
  label,
  value,
  tag,
  title,
}: {
  label: string
  value: ReactNode
  tag?: ReactNode
  title?: string
}) {
  return (
    <div title={title}>
      <dt className="flex flex-wrap items-center gap-x-1.5 text-xs font-semibold text-muted-foreground">
        {label}
        {tag}
      </dt>
      <dd className="font-mono text-lg font-semibold tabular-nums @lg:text-2xl">
        {value}
      </dd>
    </div>
  )
}

function RateStat({ search }: { search: CoordinatorState }) {
  const spedUp = useStore($gpuStatus, (status) => spedUpByGpu(search, status))
  const poolHelpers = useStore($poolBoostStatus, (status) => status.helpers)
  const live = useStore($contributions)
  let remote = search.poolRate ?? 0
  let helpers = remote > 0 ? poolHelpers : 0
  if (live?.sessionId === search.sessionId) {
    for (const [id, peer] of Object.entries(live.byId)) {
      if (id === LOCAL || !peer.active || peer.rate <= 0) continue
      remote += peer.rate
      helpers++
    }
  }
  const local = formatRateNumber(Math.max(0, search.rate - remote))
  const community = formatRate(remote)
  return (
    <Stat
      label="Rate"
      tag={
        <>
          {spedUp && <GpuTag />}
          {helpers > 0 && (
            <span className="inline-flex items-center gap-1 whitespace-nowrap text-primary normal-case tracking-normal">
              <UsersThreeIcon aria-hidden className="size-4" />
              {helpers} {helpers === 1 ? 'helper' : 'helpers'}
            </span>
          )}
        </>
      }
      title={
        helpers ? `This device ${local}/s · Community ${community}` : undefined
      }
      value={
        helpers ? (
          <span className="split-rate flex flex-wrap gap-x-1">
            <span>
              <span className="sr-only">This device </span>
              {local}
              <span className="sr-only">/s</span>
            </span>
            <span className="whitespace-nowrap text-primary">
              <span className="mr-1">+</span>
              <span className="sr-only">Community </span>
              {community}
            </span>
          </span>
        ) : search.rate > 0 ? (
          formatRate(search.rate)
        ) : (
          '—'
        )
      }
    />
  )
}

export function RunStats({ search }: { search: CoordinatorState }) {
  const running = isSearchActive(search)
  const [now, setNow] = useState(() => performance.now())
  useEffect(() => {
    if (!running) return
    const timer = window.setInterval(() => setNow(performance.now()), 1_000)
    return () => window.clearInterval(timer)
  }, [running])
  const { probability, rate, elapsed } = search
  const wait =
    probability && rate > 0 ? 1_000 / (probability * rate) : undefined
  return (
    <>
      <dl
        className={cn(
          'run-stats grid grid-cols-2 gap-y-3',
          running && '@lg:grid-cols-4'
        )}
      >
        <Stat
          label="Tested"
          value={compactNumber(search.tested)}
          title={`${search.tested.toLocaleString()} seeds tested`}
        />
        {running ? <RateStat search={search} /> : null}
        <Stat
          label="Elapsed"
          value={formatDuration(
            running ? Math.max(elapsed, now - search.startedAt) : elapsed
          )}
        />
        {running ? (
          <Stat label="Avg. per match" value={estimateDuration(wait)} />
        ) : null}
      </dl>
      {running && probability != null ? (
        <p className="text-muted-foreground text-sm">
          {probabilityLabel(probability)}
        </p>
      ) : null}
    </>
  )
}
