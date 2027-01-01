import {
  CaretRightIcon,
  CloudIcon,
  LinkBreakIcon,
  NetworkIcon,
  UsersThreeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useState } from 'react'
import { setMode } from '../../app/store/mode'
import { $nativeHost, isNativeHost } from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import { useSearchRunning } from '../search/use-search-running'
import { CommunityShare } from './CommunityShare'
import { $contributions, controller } from './controller'
import { EnvironmentRow } from './EnvironmentRow'
import { disconnectCloud, startCloudCluster } from './entry'
import { urlHost } from './native-protocol'
import { PrivateNetwork } from './PrivateNetwork'
import { ShareHost } from './ShareHost'

const $environmentsOpen = new AppStore(false)

function useSummary() {
  const { status, peers, local, cloud, nativeOrigin, nativeInviteLink } =
    useStore(controller)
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
  return {
    standalone,
    waiting,
    peers,
    summary,
    cloud,
    nativeOrigin,
    nativeInviteLink,
  }
}

export function Environments({ settings = false }: { settings?: boolean }) {
  const { standalone, summary } = useSummary()
  if (standalone !== settings) return null
  return (
    <Button
      type="button"
      variant="outline"
      onClick={() => $environmentsOpen.set(true)}
      className="h-auto min-h-11 w-full flex-wrap items-center justify-start gap-x-2 gap-y-0.5 px-3 py-2"
    >
      <NetworkIcon className="size-5 text-primary" weight="duotone" />
      Environments
      <span className="ml-auto text-xs font-normal text-muted-foreground">
        {summary}
      </span>
      <CaretRightIcon className="size-3.5 text-muted-foreground" />
    </Button>
  )
}

/** Keep the open panel mounted when a device rotates or a first match
 * switches the results to the two-column preview. */
export function EnvironmentDialog({ children }: { children: ReactNode }) {
  const {
    standalone,
    waiting,
    peers,
    summary,
    cloud,
    nativeOrigin,
    nativeInviteLink,
  } = useSummary()
  const open = useStore($environmentsOpen)
  const native = isNativeHost()
  const hostName = useStore($nativeHost, (state) => state.info?.name)
  const hostDisplay = !native
    ? location.host
    : cloud
      ? (urlHost(nativeInviteLink) ?? hostName ?? location.host)
      : (urlHost(nativeOrigin) ?? location.host)
  return (
    <Dialog open={open} onOpenChange={(next) => $environmentsOpen.set(next)}>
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
              ? 'Search with your other devices or invite the community to help.'
              : 'Enabled devices share this search. Each one tests a different range of seeds.'}
          </DialogDescription>
        </DialogHeader>
        {standalone ? (
          <Setup />
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="flex min-w-0 items-center gap-1.5">
                {cloud ? (
                  <CloudIcon aria-hidden className="size-4 text-primary" />
                ) : null}
                <code className="truncate">{hostDisplay}</code>
              </div>
              <div className="flex items-center gap-2">
                <span className="font-semibold text-primary">{summary}</span>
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
            {cloud ? <CommunityShare /> : <ShareHost />}
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}

function Setup() {
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState<string>()
  const searching = useSearchRunning()

  async function startCloud() {
    if (searching) return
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
    <div className="grid min-w-0 gap-4">
      <section className="stone grid gap-3 border bg-card p-3">
        <div className="space-y-1">
          <h3 className="flex items-center gap-2 font-semibold">
            <CloudIcon aria-hidden className="size-5 text-primary" />
            Cloud relay &amp; community helping
          </h3>
          <p className="text-sm text-muted-foreground">
            {searching
              ? 'Pause your running search before starting a cloud cluster.'
              : 'Create an instant room to pair your own devices over the internet or let community volunteers lend CPU to your search.'}
          </p>
        </div>
        {error ? (
          <p role="alert" className="text-xs text-warning">
            {error}
          </p>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            disabled={starting || searching}
            onClick={startCloud}
            className="flex-1"
          >
            <CloudIcon aria-hidden />
            {starting ? 'Starting room…' : 'Start cloud cluster'}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => {
              $environmentsOpen.set(false)
              setMode('community')
            }}
          >
            <UsersThreeIcon aria-hidden />
            Help a search
          </Button>
        </div>
      </section>

      <PrivateNetwork />
    </div>
  )
}
