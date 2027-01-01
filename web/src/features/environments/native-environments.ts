import { isNativeHost, nativeApi } from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import { resultsTabsStore, searchingTabId } from '../search/tabs'
import { $contributions, controller, LOCAL } from './controller'
import {
  type DiscoveredHost,
  mapNativeContributions,
  mapNativeControllerState,
  type NativeCommunitySnapshot,
  type NativeHelperSnapshot,
  type NativeRole,
  sameSchedule,
} from './native-protocol'
import { $poolVolunteer } from './pool-packet-runner'
import {
  $volunteerSchedule,
  DEFAULT_VOLUNTEER_SCHEDULE,
  normalizeSchedule,
  type VolunteerSchedule,
} from './volunteer-schedule'

export type {
  DiscoveredHost,
  NativeCommunitySnapshot,
  NativeControllerView,
  NativeGuildSnapshot,
  NativeHelperSnapshot,
  NativePeerView,
  NativeRole,
} from './native-protocol'

const ACTIVE_POLL_MS = 1_000
const LOCAL_POLL_MS = 3_000

export const $nativeRole = new AppStore<NativeRole>('local')
export const $nativeHelper = new AppStore<NativeHelperSnapshot | undefined>(
  undefined
)

let applyEpoch = 0
let refreshInFlight: Promise<void> | undefined

function resetControllerStandalone() {
  const cur = controller.state
  if (
    cur.status === 'standalone' &&
    cur.peers.length === 0 &&
    cur.local &&
    !cur.cloud &&
    !cur.room &&
    !cur.community &&
    !cur.error &&
    !cur.nativeOrigin &&
    !cur.nativeInviteLink
  )
    return
  controller.set({ status: 'standalone', peers: [], local: true })
}

function resetPoolVolunteerIfActive() {
  if (!$poolVolunteer.state.active) return
  $poolVolunteer.setState((prev) => ({
    ...prev,
    active: false,
    pausedBySearch: false,
    pausedBySchedule: false,
    status: 'idle',
    rate: 0,
    nextWindow: undefined,
    error: undefined,
  }))
}

function currentContributionSessionId(): number {
  const state = resultsTabsStore.state
  const tabId = searchingTabId(state) ?? state.activeId
  const search = state.tabs.find((tab) => tab.id === tabId)?.search
  return search && search.state !== 'idle' && search.state !== 'imported'
    ? search.sessionId
    : 0
}

export function applyNativeCommunitySnapshot(
  snapshot: NativeCommunitySnapshot
): void {
  applyEpoch++
  $nativeRole.set(snapshot.role)
  if (snapshot.role === 'guild') {
    const { stats } = snapshot
    const active = stats.state !== 'idle' && stats.state !== 'error'
    $poolVolunteer.setState((prev) => ({
      ...prev,
      active,
      pausedBySearch: false,
      pausedBySchedule: stats.state === 'scheduled',
      status: stats.state,
      workers: stats.workers > 0 ? stats.workers : prev.workers,
      rate: stats.rate,
      tested: stats.tested,
      packets: stats.packets ?? 0,
      matches: 0,
      poolVolunteers: stats.volunteers,
      poolSearches: stats.searches,
      nextWindow: stats.nextWindow ?? undefined,
      error: stats.error ?? undefined,
    }))
    if (active) {
      const nextSchedule = stats.schedule
        ? normalizeSchedule(stats.schedule)
        : { ...DEFAULT_VOLUNTEER_SCHEDULE, enabled: false }
      if (!sameSchedule($volunteerSchedule.state, nextSchedule))
        $volunteerSchedule.set(nextSchedule)
    }
    resetControllerStandalone()
    $contributions.set(undefined)
    $nativeHelper.set(undefined)
    return
  }

  if (snapshot.role === 'cluster' || snapshot.role === 'host') {
    controller.set(mapNativeControllerState(snapshot))
    $contributions.set(
      mapNativeContributions(
        snapshot.stats,
        currentContributionSessionId(),
        LOCAL
      )
    )
    resetPoolVolunteerIfActive()
    $nativeHelper.set(undefined)
    return
  }

  if (snapshot.role === 'helper') {
    $nativeHelper.set(snapshot.stats)
    resetControllerStandalone()
    $contributions.set(undefined)
    resetPoolVolunteerIfActive()
    return
  }

  resetControllerStandalone()
  $contributions.set(undefined)
  $nativeHelper.set(undefined)
  resetPoolVolunteerIfActive()
}

export function refreshNativeCommunity(): Promise<void> {
  if (!isNativeHost()) return Promise.resolve()
  if (refreshInFlight) return refreshInFlight
  const epoch = applyEpoch
  const promise = nativeApi<NativeCommunitySnapshot>('community')
    .then((snapshot) => {
      if (epoch === applyEpoch && snapshot)
        applyNativeCommunitySnapshot(snapshot)
    })
    .catch(() => {})
    .finally(() => {
      if (refreshInFlight === promise) refreshInFlight = undefined
    })
  refreshInFlight = promise
  return promise
}

export function initNativeEnvironments(): () => void {
  if (!isNativeHost()) return () => {}
  let stopped = false
  let timer: ReturnType<typeof setTimeout> | undefined
  let lastRole = $nativeRole.state

  const clear = () => {
    clearTimeout(timer)
    timer = undefined
  }
  const schedule = () => {
    clear()
    if (stopped || (typeof document !== 'undefined' && document.hidden)) return
    const delay = $nativeRole.state === 'local' ? LOCAL_POLL_MS : ACTIVE_POLL_MS
    timer = setTimeout(() => {
      timer = undefined
      if (stopped || (typeof document !== 'undefined' && document.hidden))
        return
      void refreshNativeCommunity().finally(schedule)
    }, delay)
  }
  const roleSub = $nativeRole.subscribe((next) => {
    const wasLocal = lastRole === 'local'
    lastRole = next
    if ((next === 'local') !== wasLocal) schedule()
  })
  const onVisibility = () => {
    if (typeof document === 'undefined') return
    if (document.hidden) clear()
    else void refreshNativeCommunity().finally(schedule)
  }
  if (typeof document !== 'undefined')
    document.addEventListener('visibilitychange', onVisibility)
  void refreshNativeCommunity().finally(schedule)

  return () => {
    stopped = true
    clear()
    roleSub.unsubscribe()
    if (typeof document !== 'undefined')
      document.removeEventListener('visibilitychange', onVisibility)
  }
}

async function runAction(
  action: string,
  body?: string | object
): Promise<NativeCommunitySnapshot> {
  const snapshot = await nativeApi<NativeCommunitySnapshot>(action, body)
  applyNativeCommunitySnapshot(snapshot)
  return snapshot
}

export const startNativeGuild = (
  workers: number,
  schedule: VolunteerSchedule
) => runAction('volunteer', { workers, schedule: normalizeSchedule(schedule) })

export const configureNativeGuild = (update: {
  workers?: number
  schedule?: VolunteerSchedule
}) =>
  runAction('configure', {
    ...(update.workers !== undefined ? { workers: update.workers } : {}),
    ...(update.schedule !== undefined
      ? { schedule: normalizeSchedule(update.schedule) }
      : {}),
  })

export const stopNativeGuild = () => runAction('leave')
export const startNativeCloudRoom = () => runAction('cloud-room')
export const shareNativeRoom = (opts: {
  enabled: boolean
  listed: boolean
  title: string
  rotate?: boolean
}) => runAction('share', opts)
export const startNativeCluster = (host: string, port: number) =>
  runAction('host', { host, port })
export const controlNativeCluster = (link: string) => runAction('control', link)
export const discoverNativeHosts = () => nativeApi<DiscoveredHost[]>('discover')
export const assistNativeHost = (
  address: string,
  name: string,
  workers: number
) => runAction('assist', { address, name, workers })
export const joinNativePublicRoom = (room: string, joinToken: string) =>
  runAction('join', { room, joinToken })
export const leaveNativeRole = () => runAction('leave')
export const configureNativePeer = (
  id: string,
  change: { name?: string; workers?: number; enabled?: boolean }
) => runAction('configure', { type: 'configure', id, ...change })
export const setNativeLocalEnabled = (enabled: boolean) =>
  runAction('configure', { type: 'local', enabled })
export const forgetNativePeer = (id: string) =>
  runAction('configure', { type: 'forget', id })

controller.nativeSend = (message) => {
  if (message.type === 'configure') {
    const { id, name, workers, enabled } = message
    void configureNativePeer(id, {
      ...(name !== undefined ? { name } : {}),
      ...(workers !== undefined ? { workers } : {}),
      ...(enabled !== undefined ? { enabled } : {}),
    }).catch(() => {})
  } else if (message.type === 'forget') {
    void forgetNativePeer(message.id).catch(() => {})
  } else if (message.type === 'community') {
    const title = (
      message.title ??
      controller.state.community?.title ??
      ''
    ).trim()
    void shareNativeRoom({
      enabled: message.enabled,
      listed: Boolean(message.listed),
      title: title || 'Community seed hunt',
      ...(message.rotate ? { rotate: true } : {}),
    }).catch(() => {})
  }
}
