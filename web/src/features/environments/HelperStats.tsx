import { BroadcastIcon } from '@phosphor-icons/react'
import { compactNumber, formatRate } from '../../shared/format'
import type { HelperStatus } from './helper'

export function HelperStats({ status }: { status: HelperStatus }) {
  const { peer, active, tested, matches, rate } = status
  const description = !peer
    ? 'Connecting…'
    : !peer.enabled
      ? 'Disabled by controller'
      : active > 0
        ? 'Searching'
        : 'Ready for searches'
  return (
    <>
      <div className="flex items-center gap-3" role="status">
        <BroadcastIcon
          aria-hidden
          weight="duotone"
          className="size-8 text-primary"
        />
        <div className="min-w-0">
          <h2 className="truncate font-semibold">{peer?.name}</h2>
          <p className="text-muted-foreground">{description}</p>
        </div>
      </div>
      <dl className="stone grid grid-cols-2 gap-4 border bg-card p-4 tabular-nums">
        {[
          ['Rate', formatRate(rate)],
          ['Workers', `${active} / ${peer?.workers ?? '—'}`],
          ['Tested', compactNumber(tested)],
          ['Matches sent', matches.toLocaleString()],
        ].map(([label, value]) => (
          <div key={label}>
            <dt className="text-xs font-semibold text-muted-foreground">
              {label}
            </dt>
            <dd className="font-mono text-xl font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
    </>
  )
}
