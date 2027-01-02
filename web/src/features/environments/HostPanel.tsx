import {
  BinocularsIcon,
  CloudIcon,
  LinkBreakIcon,
  NetworkIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useState } from 'react'
import { setMode } from '../../app/store/mode'
import { isNativeHost } from '../../engine/native-host'
import { useSearchRunning } from '../search/use-search-running'
import { CommunityShare } from './CommunityShare'
import { disconnectCloud, startCloudCluster } from './entry'
import { useSummary } from './environment-status'
import { ShareHost } from './ShareHost'

export function HostPanel({ onDevices }: { onDevices: () => void }) {
  const { status, cloud, standalone, ready, hostDisplay } = useSummary()
  const native = isNativeHost()
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState<string>()
  const searching = useSearchRunning()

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

          <div className="flex flex-wrap items-center justify-between gap-2">
            <p>Just want your own devices to help?</p>
            <Button type="button" variant="outline" onClick={onDevices}>
              <NetworkIcon aria-hidden /> Add your devices
            </Button>
          </div>
        </div>
      ) : (
        <div className="grid min-w-0 gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex min-w-0 items-center gap-1.5">
              {cloud ? (
                <CloudIcon aria-hidden className="size-4 text-primary" />
              ) : null}
              <code className="truncate">{hostDisplay}</code>
            </div>
            <div className="flex items-center gap-2">
              <span className="font-semibold text-primary">
                {status === 'online'
                  ? `${ready} ready`
                  : status === 'closed'
                    ? 'Offline'
                    : 'Connecting…'}
              </span>
              {cloud || native ? (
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
          <Button type="button" variant="outline" onClick={onDevices}>
            <NetworkIcon aria-hidden /> Manage devices
          </Button>
        </div>
      )}
    </section>
  )
}
