import { useStore } from '@tanstack/react-store'
import { $nativeHost, isNativeHost } from '../../engine/native-host'
import { resultsTabsStore, searchingTabId } from '../search/tabs'
import { useSearchRunning } from '../search/use-search-running'
import {
  $contributions,
  type Contributions,
  controller,
  type HostState,
  LOCAL,
} from './controller'
import type { WireTone } from './MapFrame'
import { urlHost } from './native-protocol'
import type { Environment } from './protocol'

/** Devices that can take work now, including this one. */
export function readyCount(
  { peers, local }: Pick<HostState, 'peers' | 'local'>,
  live?: Contributions
) {
  return (
    peers.filter(
      (peer) => peer.online && peer.enabled && !live?.byId[peer.id]?.error
    ).length + Number(local && !live?.byId[LOCAL]?.error)
  )
}

/** Show the live run even when editing another tab. Once stopped, only
 * display its totals in the results tab those numbers belong to. */
export function useContributions() {
  const sessionId = useStore(resultsTabsStore, (state) => {
    const tab = searchingTabId(state) ?? state.activeId
    const search = state.tabs.find((item) => item.id === tab)?.search
    if (!search || search.state === 'idle' || search.state === 'imported')
      return
    return search.sessionId
  })
  return useStore($contributions, (current) =>
    current && current.sessionId === sessionId ? current : undefined
  )
}

export function useLocalName() {
  const name = useStore($nativeHost, (state) => state.info?.name)
  return isNativeHost() ? name || 'Native host' : 'This device'
}

export function deviceTone(
  available: boolean,
  running: boolean,
  stats?: { active: boolean; error?: string }
): WireTone {
  if (!available || stats?.error) return 'off'
  return running && stats?.active ? 'active' : 'ready'
}

export function useEnvironment(peer?: Environment) {
  const running = useSearchRunning()
  const { status, local } = useStore(controller)
  const localName = useLocalName()
  const stats = useContributions()?.byId[peer?.id ?? LOCAL]
  const solo = status === 'standalone'
  const enabled = solo || (peer?.enabled ?? local)
  const online = peer?.online ?? true
  const error = running ? stats?.error : undefined
  const active = running && (solo || Boolean(stats?.active))
  const state = !online
    ? 'Offline'
    : !enabled
      ? 'Disabled'
      : (error ?? (active ? 'Searching' : 'Ready'))
  const tone = deviceTone(online && enabled, running, solo ? { active } : stats)
  return {
    name: peer?.name ?? localName,
    enabled,
    state,
    stats,
    tone,
    /** Settings of another device travel through the host connection. */
    locked: !!peer && status !== 'online',
  }
}

export function useSummary() {
  const host = useStore(controller)
  const live = useStore($contributions)
  const hostName = useStore($nativeHost, (state) => state.info?.name)
  const { status, cloud, nativeOrigin, nativeInviteLink } = host
  const standalone = status === 'standalone'
  const waiting = live?.waiting
  const ready = readyCount(host, live)
  const summary = standalone
    ? 'Add a device'
    : status !== 'online'
      ? status === 'closed'
        ? 'Disconnected'
        : 'Connecting…'
      : waiting
        ? 'Waiting for workers'
        : `${ready} ready`
  const hostDisplay = !isNativeHost()
    ? location.host
    : cloud
      ? (urlHost(nativeInviteLink) ?? hostName ?? location.host)
      : (urlHost(nativeOrigin) ?? location.host)
  return { ...host, standalone, waiting, ready, summary, hostDisplay }
}
