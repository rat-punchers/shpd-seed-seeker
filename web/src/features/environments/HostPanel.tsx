import { BinocularsIcon, CloudIcon, LinkBreakIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { setMode } from '../../app/store/mode'
import { CONFIG } from '../../config'
import { useSearchRunning } from '../search/use-search-running'
import { CommunityShare } from './CommunityShare'
import { $contributions, controller } from './controller'
import { EnvironmentRow } from './EnvironmentRow'
import { disconnectCloud, startCloudCluster } from './entry'
import { ShareHost } from './ShareHost'

export function HostPanel() {
  const { status, peers, local, cloud } = useStore(controller)
  const live = useStore($contributions)
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState<string>()
  const searching = useSearchRunning()
  const standalone = status === 'standalone'
  const ready =
    peers.filter(
      (peer) => peer.online && peer.enabled && !live?.byId[peer.id]?.error
    ).length + Number(local && !live?.byId.local?.error)

  async function startCloud() {
    setStarting(true)
    setError(undefined)
    try {
      await startCloudCluster()
    } catch (err) {
      setError(
        err instanceof Error ? err.message : 'Could not start cloud cluster.'
      )
    } finally {
      setStarting(false)
    }
  }

  return (
    <section
      aria-label="Share your search"
      className="grid min-w-0 gap-4 text-sm"
    >
      <DialogHeader>
        <DialogTitle className="flex items-center gap-2">
          <CloudIcon aria-hidden className="size-5 text-primary" />
          {standalone ? 'Host a search' : 'Your room'}
        </DialogTitle>
        <DialogDescription>
          {standalone
            ? 'Create a private room, then choose who can help you search.'
            : 'Enabled devices share your Find search. Every reported match is re-verified locally.'}
        </DialogDescription>
      </DialogHeader>

      {standalone ? (
        <div className="grid min-w-0 gap-4">
          <div className="stone grid gap-3 border bg-card p-4">
            <p className="text-muted-foreground">
              {searching ? (
                'Pause your local search in Find before starting a room.'
              ) : (
                <>
                  Share a link with friends or list the room in Community.
                  Choose your items and start searching in <strong>Find</strong>
                  .
                </>
              )}
            </p>
            {error ? (
              <p role="alert" className="text-xs text-warning">
                {error}
              </p>
            ) : null}
            <Button
              type="button"
              size="lg"
              disabled={starting}
              onClick={searching ? () => setMode('find') : startCloud}
            >
              <CloudIcon aria-hidden />
              {starting
                ? 'Starting room…'
                : searching
                  ? 'Go to Find'
                  : 'Create private room'}
            </Button>
          </div>

          <details className="grid min-w-0 gap-3 text-xs text-muted-foreground">
            <summary className="cursor-pointer font-semibold">
              Or self-host privately on your LAN / tailnet
            </summary>
            <div className="mt-3 grid min-w-0 gap-2">
              <p>
                Run the portable host archive or repository checkout on a
                computer you trust.
              </p>
              <code className="wrap-anywhere border bg-card p-2.5 text-foreground">
                bun seed-seeker-host/host.js
              </code>
              <a
                className="font-semibold text-primary underline underline-offset-4"
                href={`${CONFIG.links.github}/blob/main/docs/cluster.md`}
                target="_blank"
                rel="noreferrer"
              >
                Cluster setup guide
              </a>
            </div>
          </details>
        </div>
      ) : (
        <div className="grid min-w-0 gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex min-w-0 items-center gap-1.5">
              {cloud ? (
                <CloudIcon aria-hidden className="size-4 text-primary" />
              ) : null}
              <code className="truncate">{location.host}</code>
            </div>
            <div className="flex items-center gap-2">
              <span className="font-semibold text-primary">
                {status === 'online'
                  ? `${ready} ready`
                  : status === 'closed'
                    ? 'Offline'
                    : 'Connecting…'}
              </span>
              {cloud ? (
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={disconnectCloud}
                >
                  <LinkBreakIcon aria-hidden /> Disconnect
                </Button>
              ) : null}
            </div>
          </div>

          <Button type="button" size="lg" onClick={() => setMode('find')}>
            <BinocularsIcon aria-hidden />{' '}
            {searching ? 'View search in Find' : 'Choose items in Find'}
          </Button>
          {cloud ? <CommunityShare /> : <ShareHost />}
          <div className="stone min-w-0 divide-y border bg-card px-3">
            <EnvironmentRow />
            {peers.map((peer) => (
              <EnvironmentRow key={peer.id} peer={peer} />
            ))}
          </div>
        </div>
      )}
    </section>
  )
}
