import {
  GlobeHemisphereWestIcon,
  HandshakeIcon,
  LinkBreakIcon,
  SlidersHorizontalIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { isNativeHost } from '../../engine/native-host'
import { EnvironmentMap } from './EnvironmentMap'
import { disconnectCloud } from './entry'
import { useSummary } from './environment-status'
import { openGuide } from './guides'
import { HelpingMap } from './HelpingMap'
import { useHelping } from './helping'

export function useEnvironmentsSummary() {
  const helping = useHelping()
  const { standalone, peers } = useSummary()
  if (helping)
    return helping.status.error
      ? 'This device could not help the other search.'
      : 'This device is working for another search.'
  if (standalone)
    return 'Searches run on this device. Add more to find seeds faster.'
  return peers.length
    ? 'Each device tests a different range of seeds for your search.'
    : 'Your search is ready for more devices.'
}

/** See and manage every connected device. */
export function EnvironmentsOverview() {
  const helping = useHelping()
  const { standalone, waiting } = useSummary()
  return (
    <div className="grid min-w-0 gap-4">
      {helping && <HelpingMap {...helping} />}
      {(!helping || !standalone) && (
        <>
          {!standalone && <HostBar />}
          <EnvironmentMap />
          {waiting && (
            <p role="status">
              Enable a device to continue searching. To retry a failed device,
              turn it off and on.
            </p>
          )}
          {standalone && <OtherRoles />}
        </>
      )}
    </div>
  )
}

/** Where the connected devices meet, and the way out. */
function HostBar() {
  const { cloud, status, summary, hostDisplay } = useSummary()
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs">
      <span className="font-semibold text-primary">{summary}</span>
      <code className="min-w-0 truncate text-muted-foreground">
        {hostDisplay}
      </code>
      <div className="ml-auto flex gap-2">
        {cloud && (
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={status !== 'online'}
            onClick={() => openGuide('sharing')}
          >
            <GlobeHemisphereWestIcon aria-hidden /> Who can join
          </Button>
        )}
        {(cloud || isNativeHost()) && (
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={disconnectCloud}
          >
            <LinkBreakIcon aria-hidden /> Disconnect
          </Button>
        )}
      </div>
    </div>
  )
}

function OtherRoles() {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <p>Searching on another device already?</p>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          onClick={() => openGuide('help')}
        >
          <HandshakeIcon aria-hidden /> Help it from here
        </Button>
        {isNativeHost() && (
          <Button
            type="button"
            variant="outline"
            onClick={() => openGuide('control')}
          >
            <SlidersHorizontalIcon aria-hidden /> Control its host
          </Button>
        )}
      </div>
    </div>
  )
}
