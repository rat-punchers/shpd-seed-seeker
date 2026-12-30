import {
  BroadcastIcon,
  CaretRightIcon,
  CopyIcon,
  NetworkIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useRef, useState } from 'react'
import { CONFIG } from '../../config'
import { $contributions, controller } from './controller'
import { EnvironmentRow } from './EnvironmentRow'
import { JOIN_PATH } from './protocol'

function useSummary() {
  const { status, peers, local } = useStore(controller)
  const standalone = status === 'standalone'
  const live = useStore($contributions)
  const waiting = live?.waiting
  const ready =
    peers.filter(
      (peer) => peer.online && peer.enabled && !live?.byId[peer.id]?.error
    ).length + Number(local && !live?.byId.local?.error)
  const summary = standalone
    ? 'How to connect'
    : status !== 'online'
      ? status === 'closed'
        ? 'Disconnected'
        : 'Connecting…'
      : waiting
        ? 'Waiting for workers'
        : `${ready} ready`
  return { standalone, waiting, peers, summary }
}

export function Environments({ settings = false }: { settings?: boolean }) {
  const { standalone, summary } = useSummary()
  if (standalone !== settings) return null
  const trigger = (
    <DialogTrigger asChild>
      <Button
        type="button"
        variant="outline"
        className="h-auto min-h-11 w-full flex-wrap items-center justify-start gap-x-2 gap-y-0.5 px-3 py-2"
      >
        <NetworkIcon className="size-5 text-primary" weight="duotone" />
        Environments
        <span className="ml-auto text-xs font-normal text-muted-foreground">
          {summary}
        </span>
        <CaretRightIcon className="size-3.5 text-muted-foreground" />
      </Button>
    </DialogTrigger>
  )
  return settings ? <EnvironmentDialog>{trigger}</EnvironmentDialog> : trigger
}

/** Keep the open panel mounted when a device rotates or a first match
 * switches the results to the two-column preview. */
export function EnvironmentDialog({ children }: { children: ReactNode }) {
  const { standalone, waiting, peers, summary } = useSummary()
  return (
    <Dialog>
      {children}
      <DialogContent className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] gap-4 overflow-y-auto overscroll-contain p-4 sm:max-w-lg sm:p-6">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <NetworkIcon
              aria-hidden
              weight="duotone"
              className="size-6 text-primary"
            />{' '}
            Environments
          </DialogTitle>
          <DialogDescription>
            {standalone
              ? 'Search with other devices on your LAN or tailnet.'
              : 'Enabled devices share this search. Each one tests a different range of seeds.'}
          </DialogDescription>
        </DialogHeader>
        {standalone ? (
          <Setup />
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <code className="truncate">{location.host}</code>
              <span className="font-semibold text-primary">{summary}</span>
            </div>
            <div className="stone min-w-0 divide-y border bg-card px-3">
              <EnvironmentRow />
              {peers.map((peer) => (
                <EnvironmentRow key={peer.id} peer={peer} />
              ))}
            </div>
            {waiting ? (
              <p role="status">
                Enable a device to continue searching. To retry a failed device,
                turn it off and on.
              </p>
            ) : null}
            <ShareHost />
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}

function ShareHost() {
  const { status, error } = useStore(controller)
  const field = useRef<HTMLInputElement>(null)
  const [copy, setCopy] = useState('Copy')
  if (status !== 'online')
    return (
      <p role="status" className="text-warning">
        {error ?? 'Connecting to the cluster…'}
      </p>
    )
  const link = new URL(JOIN_PATH, location.origin).href
  const host = location.hostname.toLowerCase()
  const loopback =
    host.startsWith('127.') ||
    host === 'localhost' ||
    host === '::1' ||
    host === '[::1]'

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link)
      setCopy('Copied')
    } catch {
      field.current?.focus()
      field.current?.select()
      let copied = false
      try {
        copied = document.execCommand('copy')
      } catch {
        copied = false
      }
      setCopy(copied ? 'Copied' : 'Selected')
    }
  }

  return (
    <section aria-label="Add helpers" className="grid min-w-0 gap-3">
      <div className="flex items-center gap-2">
        <BroadcastIcon aria-hidden className="size-5 text-primary" />
        <h3 className="font-semibold">
          {loopback ? 'Local only' : 'Broadcasting on LAN & tailnet'}
        </h3>
      </div>
      {loopback ? (
        <p className="text-warning">
          Only this computer can reach this address. Restart the host without{' '}
          <code>--host 127.0.0.1</code> to broadcast to other devices.
        </p>
      ) : (
        <p>
          Other Seed Seeker apps and <code>seed-seeker --cluster-worker</code>{' '}
          on your LAN or tailnet discover this host automatically. Browser
          helpers can open:
        </p>
      )}
      <div className="flex min-w-0 gap-2">
        <Input
          ref={field}
          readOnly
          value={link}
          aria-label="Helper join URL"
          onFocus={(event) => event.target.select()}
          className="h-10 min-w-0 flex-1 font-mono text-xs"
        />
        <Button onClick={copyLink}>
          <CopyIcon aria-hidden />
          {copy}
        </Button>
      </div>
    </section>
  )
}

function Setup() {
  return (
    <div className="grid min-w-0 gap-3">
      <p>
        Start the cluster host from the portable host archive or a repository
        checkout on a computer you trust.
      </p>
      <code className="wrap-anywhere border bg-card p-3">
        bun seed-seeker-host/host.js
      </code>
      <p className="text-xs text-muted-foreground">
        From a built checkout, run <code>bun run cluster</code>.
      </p>
      <p>
        Open the private controller link it prints. Helpers on your LAN or
        tailnet can discover and join it immediately — no pairing code needed.
      </p>
      <a
        className="font-semibold text-primary underline underline-offset-4"
        href={`${CONFIG.links.github}/blob/main/docs/cluster.md`}
        target="_blank"
        rel="noreferrer"
      >
        Cluster setup guide
      </a>
    </div>
  )
}
