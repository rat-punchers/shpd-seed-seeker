import type { Contributions, HostState } from './controller'
import type { HelperStatus } from './helper'
import {
  type Environment,
  JOIN_PATH,
  joinUrl,
  validRoom,
  validToken,
} from './protocol'
import type { VolunteerSchedule } from './volunteer-schedule'

export type NativeRole = 'local' | 'cluster' | 'host' | 'helper' | 'guild'

export interface NativePeerView {
  id: string
  name: string
  kind: 'native' | 'browser' | 'headless'
  enabled: boolean
  online: boolean
  capacity: number
  workers: number
  active: number
  tested: number
  matches: number
  rate: number
  error: string | null
}

export interface NativeControllerView {
  state: 'idle' | 'connecting' | 'online' | 'reconnecting' | 'error'
  hosting: boolean
  origin: string | null
  error: string | null
  local: boolean
  searching: boolean
  waiting: boolean
  tested: number
  matches: number
  rate: number
  localTested: number
  localMatches: number
  localRate: number
  peers: NativePeerView[]
}

/** Match counts are intentionally omitted from native Seed Guild snapshots. */
export interface NativeGuildSnapshot {
  state: 'idle' | 'connecting' | 'standby' | 'working' | 'scheduled' | 'error'
  origin?: string
  workers: number
  rate: number
  tested: number
  packets?: number
  volunteers: number
  searches: number
  schedule: VolunteerSchedule | null
  nextWindow: string | null
  error: string | null
}

export interface NativeHelperSnapshot {
  state: 'idle' | 'connecting' | 'ready' | 'searching' | 'error'
  name: string
  capacity: number
  workers: number
  active: number
  tested: number
  matches: number
  rate: number
  error: string | null
}

export interface DiscoveredHost {
  name: string
  origin: string
  source: string
  peers: number
  compatible: boolean
}

export type NativeCommunitySnapshot =
  | { role: 'local' }
  | { role: 'cluster'; stats: NativeControllerView }
  | {
      role: 'host'
      room: string
      title: string
      enabled: boolean
      listed: boolean
      link: string | null
      stats: NativeControllerView
    }
  | { role: 'helper'; stats: NativeHelperSnapshot }
  | { role: 'guild'; stats: NativeGuildSnapshot }

export function sameSchedule(
  a: VolunteerSchedule,
  b: VolunteerSchedule
): boolean {
  return (
    a.enabled === b.enabled &&
    a.start === b.start &&
    a.end === b.end &&
    a.days.length === b.days.length &&
    a.days.every((day, index) => day === b.days[index])
  )
}

export function mapNativeControllerState(
  snapshot: Extract<NativeCommunitySnapshot, { role: 'cluster' | 'host' }>
): HostState {
  const { stats } = snapshot
  const isHost = snapshot.role === 'host'
  const status: HostState['status'] =
    stats.state === 'idle'
      ? 'standalone'
      : stats.state === 'error'
        ? 'closed'
        : stats.state
  const peers: Environment[] = stats.peers.map((peer) => ({
    id: peer.id,
    name: peer.name,
    kind: peer.kind,
    capacity: peer.capacity,
    workers: peer.workers,
    enabled: peer.enabled,
    online: peer.online,
  }))
  return {
    status,
    peers,
    local: stats.local,
    cloud: isHost,
    room: isHost ? snapshot.room : undefined,
    nativeOrigin: stats.origin ?? undefined,
    nativeInviteLink: isHost ? (snapshot.link ?? undefined) : undefined,
    community: isHost
      ? {
          title: snapshot.title,
          listed: snapshot.listed,
          invite:
            snapshot.enabled && snapshot.link ? { token: 'native' } : null,
        }
      : undefined,
    error: stats.error ?? undefined,
  }
}

export function mapNativeContributions(
  stats: NativeControllerView,
  sessionId: number,
  localId: string
): Contributions | undefined {
  const hasActivity =
    stats.searching ||
    stats.waiting ||
    stats.tested > 0 ||
    stats.localTested > 0 ||
    stats.peers.some(
      (peer) => peer.tested > 0 || peer.active > 0 || Boolean(peer.error)
    )
  if (!hasActivity) return undefined
  const localError = stats.state === 'online' ? stats.error : null
  const byId: Contributions['byId'] = {
    [localId]: {
      tested: stats.localTested,
      matches: stats.localMatches,
      rate: stats.localRate,
      active: stats.searching && stats.local && !stats.waiting && !localError,
      ...(localError ? { error: localError } : {}),
    },
  }
  for (const peer of stats.peers) {
    byId[peer.id] = {
      tested: peer.tested,
      matches: peer.matches,
      rate: peer.rate,
      active: peer.active > 0,
      ...(peer.error ? { error: peer.error } : {}),
    }
  }
  return { sessionId, byId, waiting: stats.waiting }
}

export function nativeHelperStatus(helper: NativeHelperSnapshot): HelperStatus {
  const connected = helper.state === 'ready' || helper.state === 'searching'
  return {
    tested: helper.tested,
    matches: helper.matches,
    rate: helper.rate,
    active: helper.active,
    error: helper.error ?? undefined,
    peer: connected
      ? {
          id: 'native-helper',
          name: helper.name || 'Native host',
          kind: 'native',
          capacity: helper.capacity,
          workers: helper.workers,
          enabled: true,
          online: true,
        }
      : undefined,
  }
}

export function urlHost(raw: string | undefined): string | undefined {
  if (!raw) return undefined
  try {
    return new URL(raw).host || undefined
  } catch {
    return undefined
  }
}

export function shareHostTarget(
  native: boolean,
  nativeOrigin: string | undefined,
  currentOrigin: string
): { link: string; loopback: boolean } {
  const link = native
    ? (nativeOrigin ?? '')
    : new URL(JOIN_PATH, currentOrigin).href
  let host = ''
  if (link) {
    try {
      host = new URL(link).hostname.toLowerCase()
    } catch {
      host = ''
    }
  }
  const loopback =
    host.startsWith('127.') ||
    host === 'localhost' ||
    host === '::1' ||
    host === '[::1]'
  return { link, loopback }
}

export function communityShareLink(
  native: boolean,
  nativeInviteLink: string | undefined,
  origin: string,
  room: string,
  inviteToken?: string
): string {
  if (native) return nativeInviteLink ?? ''
  return inviteToken ? joinUrl(origin, inviteToken, room) : ''
}

export function parseNativeJoinLink(
  input: string
): { room: string; joinToken: string } | undefined {
  let url: URL
  try {
    url = new URL(input.trim())
  } catch {
    return undefined
  }
  if (url.pathname.replace(/\/+$/, '') !== JOIN_PATH) return undefined
  const room = url.searchParams.get('room')
  if (!validRoom(room)) return undefined
  const token = new URLSearchParams(url.hash.slice(1)).get('join') ?? ''
  if (!validToken(token)) return undefined
  return { room, joinToken: token }
}
