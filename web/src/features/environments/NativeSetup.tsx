import {
  ArrowsClockwiseIcon,
  PlugsConnectedIcon,
  SlidersHorizontalIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { useStore } from '@tanstack/react-store'
import { useCallback, useEffect, useId, useState } from 'react'
import { maxWorkers } from '../../app/store/query'
import { $nativeHost } from '../../engine/native-host'
import { useSearchRunning } from '../search/use-search-running'
import { showDevices } from './guides'
import {
  assistNativeHost,
  controlNativeCluster,
  type DiscoveredHost,
  discoverNativeHosts,
} from './native-environments'
import { MAX_NAME, validName } from './protocol'
import { useTask } from './use-task'
import { WorkerSelect } from './WorkerSelect'

const PAUSE_FIRST = 'Pause your search in Find before changing roles.'

/** Lend the host machine to another controller. Nearby ones list themselves. */
export function NativeHelpSetup({ initial = '' }: { initial?: string }) {
  const addressId = useId()
  const nameId = useId()
  const hostName = useStore($nativeHost, (state) => state.info?.name)
  const searching = useSearchRunning()
  const max = Math.max(1, maxWorkers())
  const [address, setAddress] = useState(initial)
  const [name, setName] = useState(hostName || 'Seed Seeker')
  const [workers, setWorkers] = useState(max)
  const limit = Math.min(workers, max)
  const { busy, error, run } = useTask()

  return (
    <div className="grid min-w-0 gap-4">
      <NearbyHosts address={address} onChoose={setAddress} />
      <label htmlFor={addressId} className="grid gap-1 font-semibold">
        Address or joining link
        <Input
          id={addressId}
          spellCheck={false}
          autoComplete="off"
          placeholder="192.168.1.5:46003"
          value={address}
          onChange={(e) => setAddress(e.target.value)}
        />
      </label>
      <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-end">
        <label htmlFor={nameId} className="grid gap-1 font-semibold">
          Name to show there
          <Input
            id={nameId}
            maxLength={MAX_NAME}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <div className="grid justify-items-start gap-1 font-semibold">
          CPU limit
          <WorkerSelect
            label="CPU limit"
            max={max}
            value={limit}
            onChange={setWorkers}
          />
        </div>
      </div>
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
      {searching && <p role="status">{PAUSE_FIRST}</p>}
      <Button
        type="button"
        size="lg"
        disabled={
          busy || searching || !address.trim() || !validName(name.trim())
        }
        onClick={() =>
          void run(() =>
            assistNativeHost(address.trim(), name.trim(), limit)
          ).then((joined) => {
            if (joined) showDevices()
          })
        }
      >
        <PlugsConnectedIcon aria-hidden /> Start helping
      </Button>
    </div>
  )
}

function NearbyHosts({
  address,
  onChoose,
}: {
  address: string
  onChoose: (origin: string) => void
}) {
  const [hosts, setHosts] = useState<DiscoveredHost[]>([])
  const { busy, error, run } = useTask()
  // biome-ignore lint/correctness/useExhaustiveDependencies: `run` only sets state.
  const scan = useCallback(
    () => void run(async () => setHosts(await discoverNativeHosts())),
    []
  )
  useEffect(scan, [scan])
  return (
    <section aria-label="Nearby devices" className="grid min-w-0 gap-2">
      <div className="flex items-center justify-between gap-2">
        <h3 className="font-semibold">Nearby devices</h3>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={scan}
        >
          {busy ? (
            <Spinner className="size-4" />
          ) : (
            <ArrowsClockwiseIcon aria-hidden />
          )}
          {busy ? 'Looking…' : 'Look again'}
        </Button>
      </div>
      {hosts.map((host) => (
        <button
          key={host.origin}
          type="button"
          className="env-node min-h-14"
          data-tone="ready"
          data-selected={address === host.origin}
          aria-pressed={address === host.origin}
          disabled={!host.compatible}
          onClick={() => onChoose(host.origin)}
        >
          <span className="env-node-icon">
            <PlugsConnectedIcon aria-hidden weight="duotone" />
          </span>
          <span className="grid min-w-0 flex-1 text-left">
            <span className="truncate font-semibold">{host.name}</span>
            <span className="truncate text-xs text-muted-foreground">
              {host.compatible
                ? `${host.source} · ${host.origin}`
                : 'Uses a different Seed Seeker version'}
            </span>
          </span>
        </button>
      ))}
      {!hosts.length && !busy && (
        <p className="text-muted-foreground">
          {error ??
            'None found. On the other device, open Environments and start hosting, or enter its address below.'}
        </p>
      )}
    </section>
  )
}

/** Take over a cluster hosted by another process, such as the Bun host. */
export function NativeControlSetup({ initial = '' }: { initial?: string }) {
  const field = useId()
  const searching = useSearchRunning()
  const [link, setLink] = useState(initial)
  const { busy, error, run } = useTask()
  return (
    <form
      className="grid min-w-0 gap-3"
      onSubmit={(event) => {
        event.preventDefault()
        void run(async () => {
          const secret = link.trim()
          setLink('')
          await controlNativeCluster(secret)
          showDevices()
        })
      }}
    >
      <label htmlFor={field} className="grid gap-1 font-semibold">
        Private controller link
        <Input
          id={field}
          type="password"
          autoComplete="off"
          spellCheck={false}
          placeholder="https://…#host=…"
          value={link}
          onChange={(e) => setLink(e.target.value)}
        />
      </label>
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
      {searching && <p role="status">{PAUSE_FIRST}</p>}
      <Button
        type="submit"
        size="lg"
        disabled={busy || searching || !link.trim()}
      >
        <SlidersHorizontalIcon aria-hidden /> Take control
      </Button>
      <p className="text-xs text-muted-foreground">
        This replaces whoever controls that host now.
      </p>
    </form>
  )
}
