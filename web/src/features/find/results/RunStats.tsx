import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useState } from 'react'
import {
  compactNumber,
  estimateDuration,
  formatDuration,
  formatRate,
  probabilityLabel,
} from '../../../shared/format'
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
  value: string
  tag?: ReactNode
  title?: string
}) {
  return (
    <div title={title}>
      <dt className="flex items-center gap-1.5 text-xs font-semibold text-muted-foreground">
        {label}
        {tag}
      </dt>
      <dd className="font-mono text-lg font-semibold tabular-nums @lg:text-2xl">
        {value}
      </dd>
    </div>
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
  const spedUp = useStore($gpuStatus, (status) => spedUpByGpu(search, status))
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
        {running ? (
          <Stat
            label="Rate"
            value={rate > 0 ? formatRate(rate) : '—'}
            tag={spedUp ? <GpuTag /> : undefined}
          />
        ) : null}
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
