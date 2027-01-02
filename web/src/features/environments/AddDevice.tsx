import { BroadcastIcon, CheckCircleIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { useStore } from '@tanstack/react-store'
import { useId, useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import { useSearchRunning } from '../search/use-search-running'
import { controller } from './controller'
import { showDevices } from './guides'
import { startNativeCluster } from './native-environments'
import { RoomInvite } from './RoomInvite'
import { ShareHost } from './ShareHost'
import { useTask } from './use-task'

/** Bring another device into this search. */
export function AddDevice() {
  const { status, cloud, peers } = useStore(controller)
  const searching = useSearchRunning()
  const standalone = status === 'standalone'
  const online = peers.filter((peer) => peer.online)
  if (standalone && searching)
    return (
      <p role="status">
        Pause your search in Find first. You can resume it with every device.
      </p>
    )
  return (
    <div className="grid min-w-0 gap-4">
      {standalone && isNativeHost() && <LocalNetwork />}
      {standalone || cloud ? <RoomInvite /> : <ShareHost />}
      {!standalone && (
        <div className="flex flex-wrap items-center justify-between gap-3 border-t pt-4">
          <p role="status" className="flex items-center gap-2 font-semibold">
            {online.length ? (
              <CheckCircleIcon
                aria-hidden
                weight="fill"
                className="size-5 text-primary"
              />
            ) : (
              <Spinner className="size-4" />
            )}
            {online.length === 0
              ? 'Waiting for a device…'
              : online.length === 1
                ? `${online[0]?.name} connected`
                : `${online.length} devices connected`}
          </p>
          <Button
            type="button"
            variant={online.length ? 'default' : 'outline'}
            onClick={showDevices}
          >
            See your devices
          </Button>
        </div>
      )}
    </div>
  )
}

function LocalNetwork() {
  const bindId = useId()
  const portId = useId()
  const [bindHost, setBindHost] = useState('0.0.0.0')
  const [port, setPort] = useState('46003')
  const { busy, error, run } = useTask()
  const parsedPort = Number(port)
  const valid =
    bindHost.trim() &&
    port.trim() &&
    Number.isInteger(parsedPort) &&
    parsedPort >= 0 &&
    parsedPort <= 65535
  return (
    <section className="stone grid min-w-0 gap-3 border bg-card p-4">
      <div className="grid gap-1">
        <h3 className="flex items-center gap-2 font-semibold">
          <BroadcastIcon aria-hidden className="size-5 text-primary" />
          On your network
        </h3>
        <p className="text-muted-foreground">
          Seed Seeker apps on your LAN or Tailscale find this machine by
          themselves.
        </p>
      </div>
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
      <Button
        type="button"
        size="lg"
        disabled={busy || !valid}
        onClick={() =>
          void run(() => startNativeCluster(bindHost.trim(), parsedPort))
        }
      >
        <BroadcastIcon aria-hidden />
        {busy ? 'Starting…' : 'Let nearby devices join'}
      </Button>
      <details className="min-w-0">
        <summary className="text-xs font-semibold text-muted-foreground">
          Network address
        </summary>
        <div className="mt-2 grid grid-cols-[minmax(0,1fr)_6.5rem] gap-2">
          <label htmlFor={bindId} className="grid gap-1 text-xs font-semibold">
            Listen on IPv4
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
        <p className="mt-2 text-xs text-muted-foreground">
          0.0.0.0 accepts private addresses on every network this machine is on.
        </p>
      </details>
    </section>
  )
}
