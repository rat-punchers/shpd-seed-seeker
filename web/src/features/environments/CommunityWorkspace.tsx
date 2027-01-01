import {
  CloudIcon,
  NetworkIcon,
  PlusIcon,
  QrCodeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Dialog, DialogContent } from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { formatRate } from '../../shared/format'
import { Brazier } from '../../shared/ui/WorkspaceHeading'
import { totals } from './CommunityStats'
import { controller } from './controller'
import { HostPanel } from './HostPanel'
import { JoinDialog } from './JoinDialog'
import { LobbyPanel } from './LobbyPage'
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
