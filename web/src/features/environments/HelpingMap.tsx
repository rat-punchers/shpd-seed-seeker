import { DesktopIcon, LinkBreakIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { isNativeHost } from '../../engine/native-host'
import { formatRate } from '../../shared/format'
import { stopBrowserHelper } from './browser-helper'
import { useLocalName } from './environment-status'
import { openGuide } from './guides'
import { HelperStats } from './HelperStats'
import type { Helping } from './helping'
import { MapFrame } from './MapFrame'
import { leaveNativeRole } from './native-environments'
import { useTask } from './use-task'

export function HelpingMap({ origin, status }: Helping) {
  const name = useLocalName()
  const { busy, error, run } = useTask()
  const { peer, active, rate } = status
  const searching = active > 0
  const problem = error ?? status.error
  const state = status.error
    ? 'Not connected'
    : !peer
      ? 'Connecting…'
      : searching
        ? 'Searching'
        : 'Ready'
  const tone =
    status.error || !peer?.enabled ? 'off' : searching ? 'active' : 'ready'
  return (
    <div className="grid min-w-0 gap-4">
      <MapFrame
        title={origin ? new URL(origin).host : 'Another device'}
        detail={searching ? 'Searching' : 'Runs the search'}
        active={searching}
        rows={[
          {
            id: 'local',
            tone,
            route: 'Helping',
            node: (
              <section aria-label={name} className="env-node" data-tone={tone}>
                <span className="env-node-icon">
                  <DesktopIcon aria-hidden weight="duotone" />
                </span>
                <div className="min-w-0 flex-1">
                  <h3 className="truncate font-semibold">{name}</h3>
                  <p className="truncate text-xs tabular-nums">
                    {state}
                    {searching &&
                      ` · ${formatRate(rate).replace('/s', ' seeds/s')}`}
                  </p>
                </div>
              </section>
            ),
          },
        ]}
      />
      {problem ? (
        <p role="alert" className="text-warning">
          {problem}
        </p>
      ) : (
        <HelperStats status={status} />
      )}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="min-w-0 flex-1 basis-60 text-muted-foreground">
          {isNativeHost()
            ? 'Runs on the host machine, even with this page closed.'
            : 'Keep this tab open. You can use the rest of Seed Seeker while it helps.'}
        </p>
        <Button
          type="button"
          variant="outline"
          disabled={busy}
          onClick={() =>
            void run(async () => {
              if (isNativeHost()) await leaveNativeRole()
              else stopBrowserHelper()
              if (status.error) openGuide('help', origin)
            })
          }
        >
          <LinkBreakIcon aria-hidden />
          {status.error ? 'Try another address' : 'Stop helping'}
        </Button>
      </div>
    </div>
  )
}
