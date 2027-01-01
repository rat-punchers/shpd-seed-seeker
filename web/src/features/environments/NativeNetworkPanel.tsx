import {
  BroadcastIcon,
  LinkBreakIcon,
  MagnifyingGlassIcon,
  NetworkIcon,
  PlugsConnectedIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useId, useState } from 'react'
import { maxWorkers } from '../../app/store/query'
import { $nativeHost } from '../../engine/native-host'
import { useSearchRunning } from '../search/use-search-running'
import { HelperStats } from './HelperStats'
import {
  $nativeHelper,
  assistNativeHost,
  controlNativeCluster,
  type DiscoveredHost,
  discoverNativeHosts,
  leaveNativeRole,
  startNativeCluster,
} from './native-environments'
import { nativeHelperStatus } from './native-protocol'
import { MAX_NAME, validName } from './protocol'
import { WorkerSelect } from './WorkerSelect'

export function NativeNetworkPanel({ initial = '' }: { initial?: string }) {
  const bindId = useId()
  const portId = useId()
  const addrId = useId()
  const nameId = useId()
  const controlId = useId()
  const hostInfo = useStore($nativeHost, (state) => state.info)
  const helper = useStore($nativeHelper)
  const searching = useSearchRunning()
  const max = Math.max(1, maxWorkers())
  const [bindHost, setBindHost] = useState('0.0.0.0')
  const [port, setPort] = useState('46003')
  const [address, setAddress] = useState(initial)
  const [name, setName] = useState(hostInfo?.name || 'Seed Seeker')
  const [workers, setWorkers] = useState(max)
  const [controlLink, setControlLink] = useState('')
  const [hosts, setHosts] = useState<DiscoveredHost[]>()
  const [scanning, setScanning] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()

  async function run(task: () => Promise<unknown>) {
    setBusy(true)
    setError(undefined)
    try {
      await task()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Request failed.')
    } finally {
      setBusy(false)
    }
  }

  async function scan() {
    setScanning(true)
    setError(undefined)
    try {
      setHosts(await discoverNativeHosts())
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Discovery failed.')
    } finally {
      setScanning(false)
    }
  }

  if (helper) {
    return (
      <section
        aria-label="LAN and Tailnet"
        className="stone grid min-w-0 gap-3 border bg-card p-3 text-sm"
      >
        <HelperStats status={nativeHelperStatus(helper)} />
        {error && (
          <p role="alert" className="text-xs text-warning">
            {error}
          </p>
        )}
        <Button
          type="button"
          variant="outline"
          disabled={busy}
          onClick={() => void run(leaveNativeRole)}
        >
          <LinkBreakIcon aria-hidden /> Stop helping
        </Button>
      </section>
    )
  }

  const parsedPort = Number(port)
  const validPort =
    Number.isInteger(parsedPort) && parsedPort >= 0 && parsedPort <= 65535
  const clampedWorkers = Math.min(workers, max)

  return (
    <section
      aria-label="LAN and Tailnet"
      className="stone grid min-w-0 gap-4 border bg-card p-3 text-sm"
    >
      <div className="grid min-w-0 gap-1">
        <h3 className="flex items-center gap-2 font-semibold">
          <NetworkIcon className="size-5 text-primary" aria-hidden />
          LAN &amp; Tailnet
        </h3>
        <p className="text-muted-foreground">
          Host a private cluster on this machine, or help another cluster on
          your LAN or tailnet.
        </p>
      </div>
      {error && (
        <p role="alert" className="text-xs text-warning">
          {error}
        </p>
      )}
      <div className="grid min-w-0 gap-2 border-t pt-3">
        <h4 className="flex items-center gap-1.5 font-semibold">
          <BroadcastIcon aria-hidden className="size-4 text-primary" />
          Host cluster on this machine
        </h4>
        <div className="grid grid-cols-[minmax(0,1fr)_6.5rem] gap-2">
          <label htmlFor={bindId} className="grid gap-1 text-xs font-semibold">
            Bind IPv4
            <Input
              id={bindId}
              value={bindHost}
              spellCheck={false}
              onChange={(e) => setBindHost(e.target.value)}
            />
          </label>
          <label htmlFor={portId} className="grid gap-1 text-xs font-semibold">
            Port
            <Input
              id={portId}
              type="number"
              min={0}
              max={65535}
              value={port}
              onChange={(e) => setPort(e.target.value)}
            />
          </label>
        </div>
        <Button
          type="button"
          variant="outline"
          disabled={busy || searching || !bindHost.trim() || !validPort}
          onClick={() =>
            void run(() => startNativeCluster(bindHost.trim(), parsedPort))
          }
        >
          <BroadcastIcon aria-hidden /> Start LAN cluster
        </Button>
      </div>

      <div className="grid min-w-0 gap-2 border-t pt-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h4 className="flex items-center gap-1.5 font-semibold">
            <PlugsConnectedIcon aria-hidden className="size-4 text-primary" />
            Help another cluster
          </h4>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={scanning}
            onClick={() => void scan()}
          >
            <MagnifyingGlassIcon aria-hidden />
            {scanning ? 'Scanning…' : 'Discover hosts'}
          </Button>
        </div>
        {hosts &&
          (hosts.length ? (
            <div className="grid gap-1.5">
              {hosts.map((host) => (
                <Button
                  key={host.origin}
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={!host.compatible}
                  className="h-auto justify-between py-1.5 text-left"
                  onClick={() => setAddress(host.origin)}
                >
                  <span className="truncate font-semibold">{host.name}</span>
                  <span className="truncate font-mono text-xs text-muted-foreground">
                    {host.compatible
                      ? `${host.origin} · ${host.source}`
                      : 'Version mismatch'}
                  </span>
                </Button>
              ))}
            </div>
          ) : (
            <p className="text-xs text-muted-foreground">
              No hosts found on LAN or tailnet.
            </p>
          ))}
        <label htmlFor={addrId} className="grid gap-1 text-xs font-semibold">
          Cluster address
          <Input
            id={addrId}
            spellCheck={false}
            placeholder="http://192.168.1.5:46003"
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <div className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-end">
          <label htmlFor={nameId} className="grid gap-1 text-xs font-semibold">
            Helper name
            <Input
              id={nameId}
              maxLength={MAX_NAME}
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <WorkerSelect
            label="Helper workers"
            max={max}
            value={clampedWorkers}
            onChange={setWorkers}
          />
        </div>
        <Button
          type="button"
          disabled={
            busy || searching || !address.trim() || !validName(name.trim())
          }
          onClick={() =>
            void run(async () => {
              await assistNativeHost(
                address.trim(),
                name.trim(),
                clampedWorkers
              )
              setAddress('')
            })
          }
        >
          <PlugsConnectedIcon aria-hidden /> Help this cluster
        </Button>
      </div>

      <details className="min-w-0 border-t pt-3">
        <summary className="cursor-pointer text-xs font-semibold text-muted-foreground">
          Control an external cluster
        </summary>
        <div className="mt-2 grid gap-2">
          <label
            htmlFor={controlId}
            className="grid gap-1 text-xs font-semibold"
          >
            Private controller link
            <Input
              id={controlId}
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="https://…#host=…"
              value={controlLink}
              onChange={(e) => setControlLink(e.target.value)}
            />
          </label>
          <Button
            type="button"
            variant="outline"
            disabled={busy || searching || !controlLink.trim()}
            onClick={() =>
              void run(async () => {
                const link = controlLink.trim()
                setControlLink('')
                await controlNativeCluster(link)
              })
            }
          >
            Take control
          </Button>
        </div>
      </details>
    </section>
  )
}
