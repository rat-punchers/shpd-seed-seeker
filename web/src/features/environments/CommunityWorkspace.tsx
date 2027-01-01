import {
  CloudIcon,
  LinkBreakIcon,
  NetworkIcon,
  PlugsConnectedIcon,
  PlusIcon,
  QrCodeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Dialog, DialogContent } from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import { compactNumber, formatRate } from '../../shared/format'
import { Brazier } from '../../shared/ui/WorkspaceHeading'
import { totals } from './CommunityStats'
import { controller } from './controller'
import { HostPanel } from './HostPanel'
import { JoinDialog } from './JoinDialog'
import { LobbyPanel } from './LobbyPage'
import { $nativeHelper, leaveNativeRole } from './native-environments'
import { PoolVolunteerCard } from './PoolVolunteerCard'
import { ProfileDialog } from './ProfileDialog'
import type { PublicSearchListing } from './protocol'
import { useCommunity } from './use-community'

export function CommunityWorkspace() {
  const [dialog, setDialog] = useState<
    'host' | 'join' | 'network' | PublicSearchListing
  >()
  const state = useCommunity(!dialog)
  const { rate, helpers, running, reporting } = totals(state.data)
  const { room, status } = useStore(controller)
  const nativeHelper = useStore($nativeHelper)
  const hosting = status !== 'standalone'
  const host = () => setDialog('host')
  const close = () => setDialog(undefined)
  return (
    <div className="community-wrap">
      <div className="workbench community-board">
        <header className="community-banner">
          <div className="workbench-title">
            <Brazier />
            <div className="relative">
              <h2 className="font-pixel">Community</h2>
              <p className="mt-1 hidden text-[15px] min-[960px]:block">
                Find rare seeds together.
              </p>
              <p className="mt-1 text-xs tabular-nums min-[960px]:hidden">
                {state.data?.searches.length ? (
                  <>
                    {running} running · {helpers}{' '}
                    {helpers === 1 ? 'helper' : 'helpers'}
                    {(!running || reporting > 0) && (
                      <span className="max-[360px]:hidden">
                        {' '}
                        · {formatRate(rate).replace('/s', ' seeds/s')}
                      </span>
                    )}
                  </>
                ) : (
                  'Find rare seeds together.'
                )}
              </p>
            </div>
            <Brazier />
          </div>
          <div className="community-actions">
            <ProfileDialog />
            <Button variant="outline" onClick={() => setDialog('join')}>
              <QrCodeIcon aria-hidden /> Join by link
            </Button>
            <Button onClick={host}>
              {hosting ? (
                <CloudIcon aria-hidden />
              ) : (
                <PlusIcon weight="bold" aria-hidden />
              )}
              {hosting ? 'Your room' : 'Host a search'}
            </Button>
          </div>
        </header>
        <div className="flex justify-center px-4 pt-3">
          <Button variant="outline" onClick={() => setDialog('network')}>
            <NetworkIcon aria-hidden /> LAN &amp; Tailnet
          </Button>
        </div>
        {isNativeHost() && nativeHelper ? (
          <section
            aria-label="Helping a search"
            className="community-panel stone mx-4 mt-3 flex flex-wrap items-center justify-between gap-3 bg-card"
          >
            <div className="grid min-w-0 gap-1">
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <h3 className="flex items-center gap-1.5 font-pixel text-px-1">
                  <PlugsConnectedIcon
                    weight="duotone"
                    className="size-5 text-primary"
                    aria-hidden
                  />
                  Helping {nativeHelper.name || 'a search'}
                </h3>
                <span role="status" className="text-sm font-medium">
                  {nativeHelper.error ??
                    (nativeHelper.state === 'searching'
                      ? 'Searching'
                      : nativeHelper.state === 'ready'
                        ? 'Ready'
                        : 'Connecting…')}
                </span>
              </div>
              <p className="text-sm text-muted-foreground tabular-nums">
                {nativeHelper.rate > 0 && (
                  <>{formatRate(nativeHelper.rate)} · </>
                )}
                {compactNumber(nativeHelper.tested)} tested ·{' '}
                {nativeHelper.matches.toLocaleString()}{' '}
                {nativeHelper.matches === 1 ? 'match' : 'matches'}
              </p>
            </div>
            <Button
              variant="outline"
              onClick={() => void leaveNativeRole().catch(() => {})}
            >
              <LinkBreakIcon aria-hidden /> Stop helping
            </Button>
          </section>
        ) : null}
        <PoolVolunteerCard
          pool={state.data?.pool}
          paused={Boolean(dialog) || (!state.data && !state.failed)}
        />
        <LobbyPanel
          {...state}
          ownRoom={room}
          onHelp={setDialog}
          onHost={host}
        />
      </div>
      <Dialog
        open={dialog === 'host'}
        onOpenChange={(open) => {
          if (!open) close()
        }}
      >
        <DialogContent className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto overscroll-contain sm:max-w-lg">
          <HostPanel />
        </DialogContent>
      </Dialog>
      {dialog && dialog !== 'host' && (
        <JoinDialog
          room={typeof dialog === 'string' ? undefined : dialog}
          privateNetwork={dialog === 'network'}
          onClose={close}
        />
      )}
    </div>
  )
}
