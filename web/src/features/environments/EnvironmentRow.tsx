import {
  DesktopIcon,
  DevicesIcon,
  HardDrivesIcon,
  PencilSimpleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { Switch } from '@seed-seeker/design/ui/switch'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { $workerCount, maxWorkers, setWorkerCount } from '../../app/store/query'
import { $nativeHost, isNativeHost } from '../../engine/native-host'
import { compactNumber, formatRate } from '../../shared/format'
import { resultsTabsStore, searchingTabId } from '../search/tabs'
import { useSearchRunning } from '../search/use-search-running'
import { $contributions, controller, LOCAL } from './controller'
import { setNativeLocalEnabled } from './native-environments'
import { type Environment, MAX_NAME, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

function EditPeer({ peer, close }: { peer: Environment; close: () => void }) {
  const [name, setName] = useState(peer.name)
  const [confirm, setConfirm] = useState(false)
  function save() {
    if (!validName(name)) return
    controller.configure(peer, { name })
    close()
  }

  return (
    <div className="grid min-w-0 gap-2 border-t pt-3">
      <label htmlFor={`environment-${peer.id}`} className="grid gap-1.5">
        Environment name
        <Input
          id={`environment-${peer.id}`}
          value={name}
          maxLength={MAX_NAME}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !confirm) save()
          }}
        />
      </label>
      {confirm ? <p>Disconnect and remove this device?</p> : null}
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="destructive"
          className="mr-auto"
          onClick={() =>
            confirm
              ? controller.send({ type: 'forget', id: peer.id })
              : setConfirm(true)
          }
        >
          {confirm ? 'Forget device' : 'Forget…'}
        </Button>
        <Button size="sm" variant="outline" onClick={close}>
          Cancel
        </Button>
        {!confirm ? (
          <Button size="sm" disabled={!validName(name)} onClick={save}>
            Save
          </Button>
        ) : null}
      </div>
    </div>
  )
}

export function EnvironmentRow({ peer }: { peer?: Environment }) {
  const running = useSearchRunning()
  const [edit, setEdit] = useState(false)
  const { status, local } = useStore(controller)
  const native = isNativeHost()
  const nativeInfo = useStore($nativeHost, (state) => state.info)
  const id = peer?.id ?? LOCAL
  const count = useStore($workerCount)
  // Show the live run even when editing another tab. Once stopped, only
  // display its totals in the results tab those numbers belong to.
  const sessionId = useStore(resultsTabsStore, (state) => {
    const tab = searchingTabId(state) ?? state.activeId
    const search = state.tabs.find((item) => item.id === tab)?.search
    if (!search || search.state === 'idle' || search.state === 'imported')
      return
    return search.sessionId
  })
  const stats = useStore($contributions, (current) =>
    current && current.sessionId === sessionId ? current.byId[id] : undefined
  )
  const name =
    peer?.name ?? (native ? nativeInfo?.name || 'Native host' : 'This device')
  const enabled = peer?.enabled ?? local
  const online = peer?.online ?? true
  const Icon = !peer
    ? DesktopIcon
    : peer.kind === 'headless'
      ? HardDrivesIcon
      : DevicesIcon
  const state = !online
    ? 'Offline'
    : !enabled
      ? 'Disabled'
      : running && stats?.error
        ? stats.error
        : running && stats?.active
          ? 'Searching'
          : 'Ready'
  const locked = !!peer && status !== 'online'
  return (
    <section aria-label={name} className="grid min-w-0 gap-2 py-3">
      <div className="flex min-w-0 items-center gap-2">
        <Icon
          aria-hidden
          weight="duotone"
          className="size-6 shrink-0 text-primary"
        />
        <h3 className="min-w-0 truncate font-semibold" title={name}>
          {name}
        </h3>
        {peer ? (
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label={`Edit ${name}`}
            disabled={locked}
            onClick={() => setEdit(!edit)}
          >
            <PencilSimpleIcon />
          </Button>
        ) : null}
        <Switch
          aria-label={`Use ${name}`}
          checked={enabled}
          className="ml-auto"
          disabled={locked}
          onCheckedChange={(next) => {
            if (peer) controller.configure(peer, { enabled: next })
            else if (native) {
              controller.setState((state) => ({ ...state, local: next }))
              void setNativeLocalEnabled(next).catch(() => {})
            } else controller.setState((state) => ({ ...state, local: next }))
          }}
        />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-xs font-medium">
          <span
            aria-hidden
            className={`size-2 rounded-full ${online && enabled && !stats?.error ? 'bg-primary' : 'bg-muted-foreground'}`}
          />
          {state}
        </span>
        <WorkerSelect
          max={peer?.capacity ?? maxWorkers()}
          value={peer?.workers ?? count}
          label={`${name} workers`}
          disabled={locked || (!peer && running)}
          onChange={(workers) =>
            peer
              ? controller.configure(peer, { workers })
              : setWorkerCount(workers)
          }
        />
      </div>
      {!peer && !local ? (
        <p className="text-xs text-muted-foreground">
          Only helpers scan new ranges. Changing the query still checks saved
          matches on this device.
        </p>
      ) : null}
      {stats ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs tabular-nums text-muted-foreground">
          <strong className="text-foreground">
            {formatRate(stats.rate).replace('/s', ' seeds/s')}
          </strong>
          <span title={stats.tested.toLocaleString()}>
            {compactNumber(stats.tested)} tested
          </span>
          <span>
            {stats.matches.toLocaleString()}{' '}
            {stats.matches === 1 ? 'match' : 'matches'}
          </span>
        </div>
      ) : null}
      {peer && edit && !locked ? (
        <EditPeer peer={peer} close={() => setEdit(false)} />
      ) : null}
    </section>
  )
}
