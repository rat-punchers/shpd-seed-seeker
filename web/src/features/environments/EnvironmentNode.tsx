import {
  DesktopIcon,
  DevicesIcon,
  HardDrivesIcon,
  PlusIcon,
} from '@phosphor-icons/react'
import { Switch } from '@seed-seeker/design/ui/switch'
import { useStore } from '@tanstack/react-store'
import { $workerCount } from '../../app/store/query'
import { isNativeHost } from '../../engine/native-host'
import { compactNumber, formatRate } from '../../shared/format'
import { controller } from './controller'
import { useEnvironment } from './environment-status'
import { setNativeLocalEnabled } from './native-environments'
import type { Environment } from './protocol'

function setEnabled(peer: Environment | undefined, enabled: boolean) {
  if (peer) return controller.configure(peer, { enabled })
  controller.setState((state) => ({ ...state, local: enabled }))
  if (isNativeHost()) void setNativeLocalEnabled(enabled).catch(() => {})
}

/** One device on the map. Without a peer it is the device running the app,
 * whose own settings are under Performance. */
export function EnvironmentNode({
  peer,
  selected = false,
  onSelect,
}: {
  peer?: Environment
  selected?: boolean
  onSelect?: () => void
}) {
  const { name, enabled, state, stats, tone, locked } = useEnvironment(peer)
  const standalone = useStore(controller, (s) => s.status === 'standalone')
  const localWorkers = useStore($workerCount)
  const workers = peer?.workers ?? localWorkers
  const Icon = !peer
    ? DesktopIcon
    : peer.kind === 'headless'
      ? HardDrivesIcon
      : DevicesIcon
  return (
    <section
      aria-label={name}
      className="env-node"
      data-tone={tone}
      data-selected={selected}
    >
      {onSelect && (
        <button
          type="button"
          className="absolute inset-0"
          aria-label={`Manage ${name}`}
          aria-expanded={selected}
          onClick={onSelect}
        />
      )}
      <span className="env-node-icon">
        <Icon aria-hidden weight="duotone" />
      </span>
      <div className="min-w-0 flex-1 text-xs tabular-nums">
        <h3 className="truncate text-sm font-semibold" title={name}>
          {name}
        </h3>
        <p className="flex gap-1.5 truncate">
          <span className="truncate" title={state}>
            {state}
          </span>
          {stats && (
            <strong>{formatRate(stats.rate).replace('/s', ' seeds/s')}</strong>
          )}
        </p>
        <p className="truncate text-muted-foreground">
          {stats ? (
            <>
              <span title={stats.tested.toLocaleString()}>
                {compactNumber(stats.tested)} tested
              </span>{' '}
              · {stats.matches.toLocaleString()}{' '}
              {stats.matches === 1 ? 'match' : 'matches'}
            </>
          ) : (
            `${workers} ${workers === 1 ? 'worker' : 'workers'}`
          )}
        </p>
      </div>
      {!standalone && (
        <Switch
          size="sm"
          className="z-1"
          aria-label={`Use ${name}`}
          checked={enabled}
          disabled={locked}
          onCheckedChange={(next) => setEnabled(peer, next)}
        />
      )}
    </section>
  )
}

/** An empty place on the map that starts one of the setup guides. */
export function AddNode({
  title,
  detail,
  onClick,
}: {
  title: string
  detail: string
  onClick: () => void
}) {
  return (
    <button
      type="button"
      className="env-node"
      data-tone="add"
      onClick={onClick}
    >
      <span className="env-node-icon">
        <PlusIcon aria-hidden weight="bold" />
      </span>
      <span className="grid min-w-0 flex-1 text-left">
        <span className="font-semibold">{title}</span>
        <span className="text-xs text-muted-foreground">{detail}</span>
      </span>
    </button>
  )
}
