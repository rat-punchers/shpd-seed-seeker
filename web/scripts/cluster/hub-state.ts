import {
  createHash,
  randomBytes,
  randomUUID,
  timingSafeEqual,
} from 'node:crypto'
import type { SearchSummary } from '../../src/features/environments/community'
import {
  type Device,
  type Environment,
  type Hello,
  type HostRequest,
  VERSION,
  validCount,
  validName,
  validPeerId,
  validTitle,
} from '../../src/features/environments/protocol'
import { type ActivitySnapshot, readSummary } from './public-activity'

export const HOST_GRACE_MS = 60_000
export const MAX_MEMBERS = 128
export const MAX_MEMBERS_PER_IP = 8
export const MAX_COMMUNITY_WORKERS = 64

export type LobbySyncMode = 'none' | 'throttled' | 'toggle' | 'immediate'

export interface StoredCommunity {
  token: string
  listed: boolean
  title: string
  searching: boolean
  summary?: SearchSummary
}

export interface CommunityRecord extends StoredCommunity {
  credential: Buffer
}

export interface HubSnapshot {
  engine: string
  nativeEngine?: string
  openJoin?: boolean
  hostDigest: string
  generation?: string
  hostLeftAt?: number
  community?: StoredCommunity
  activity?: ActivitySnapshot
  members: Array<{
    peer: Environment
    credential: string
    contributor?: string
    sameOwner?: boolean
    clientHash?: string
  }>
}

export type SocketRole = { kind: 'host' } | { kind: 'member'; id: string }

export interface MemberRecord<S> {
  peer: Environment
  credential: Buffer
  socket?: S
  contributor?: string
  sameOwner?: boolean
  clientHash?: string
}

export const validClientHash = (value: unknown): value is string =>
  typeof value === 'string' && /^[a-zA-Z0-9_-]{1,128}$/.test(value)

export function allowMember<S>(
  members: Map<string, MemberRecord<S>>,
  hash?: string,
  replacing?: MemberRecord<S>
) {
  if (!hash) return true
  let count = 0
  for (const m of members.values())
    if (m !== replacing && m.peer.online && m.clientHash === hash) count++
  return count < MAX_MEMBERS_PER_IP
}

export const secret = () => randomBytes(24).toString('base64url')
export const digest = (token: string) =>
  createHash('sha256').update(token).digest()
export const sameSecret = (a: Buffer | undefined, b: Buffer | undefined) =>
  !!a && !!b && a.length === b.length && timingSafeEqual(a, b)

export function validateHostHello(
  message: Extract<Hello, { role: 'host' }>,
  hostDigest: Buffer,
  generation: Buffer | undefined
):
  | { ok: true; nextGeneration?: Buffer }
  | { ok: false; code: number; reason: string } {
  if ('resume' in message) {
    if (
      message.resume !== true ||
      !sameSecret(digest(message.token), generation)
    )
      return {
        ok: false,
        code: 4002,
        reason: 'Controller opened in another tab or app',
      }
    return { ok: true }
  }
  const next =
    typeof message.generation === 'string' &&
    /^[a-zA-Z0-9_-]{32}$/.test(message.generation)
      ? digest(message.generation)
      : undefined
  if (
    !sameSecret(digest(message.token), hostDigest) ||
    !next ||
    sameSecret(next, hostDigest)
  )
    return { ok: false, code: 4003, reason: 'Pairing expired or revoked' }
  return { ok: true, nextGeneration: next }
}

export function engineMatches(
  message: Hello,
  resumedKind: Device['kind'] | undefined,
  engine: string,
  nativeEngine?: string
) {
  const kind = message.role === 'join' ? message.device?.kind : resumedKind
  const native =
    kind === 'native' ||
    (message.role === 'host' && message.engine === nativeEngine)
  const expected = native ? nativeEngine : engine
  return (
    message.version === VERSION && !!expected && message.engine === expected
  )
}

export const hostExpired = (
  hostOnline: boolean,
  hostLeftAt: number | undefined,
  now = Date.now()
) =>
  !hostOnline && hostLeftAt !== undefined && now - hostLeftAt >= HOST_GRACE_MS

export function buildJoinedPeer(
  device: Device | undefined,
  kind: 'open' | 'community' = 'open'
): Environment | null {
  if (
    !device ||
    !validCount(device.capacity) ||
    !validName(device.name) ||
    !['browser', 'headless', 'native'].includes(device.kind)
  )
    return null
  const capacity =
    kind === 'community'
      ? Math.min(device.capacity, MAX_COMMUNITY_WORKERS)
      : device.capacity
  return {
    id: randomUUID(),
    name: device.name.normalize('NFC').trim(),
    kind: device.kind,
    capacity,
    workers: capacity,
    enabled: true,
    online: true,
  }
}

export function applyConfigure(
  peer: Environment,
  message: Extract<HostRequest, { type: 'configure' }>
): boolean {
  const {
    workers = peer.workers,
    enabled = peer.enabled,
    name = peer.name,
  } = message
  if (
    !validPeerId(peer.id) ||
    message.id !== peer.id ||
    !validCount(workers, peer.capacity) ||
    !validName(name) ||
    typeof enabled !== 'boolean'
  )
    return false
  const trimmed = name.normalize('NFC').trim()
  if (
    peer.enabled === enabled &&
    peer.workers === workers &&
    peer.name === trimmed
  )
    return false
  peer.enabled = enabled
  peer.workers = workers
  peer.name = trimmed
  return true
}

export function nextCommunity(
  current: CommunityRecord | undefined,
  message: Extract<HostRequest, { type: 'community' }>
): CommunityRecord | undefined {
  if (!message.enabled) return undefined
  const token = !current || message.rotate ? secret() : current.token
  const rawTitle = message.title ?? current?.title ?? 'Community hunt'
  const title = validTitle(rawTitle)
    ? rawTitle.normalize('NFC').trim()
    : 'Community hunt'
  const listed =
    typeof message.listed === 'boolean'
      ? message.listed
      : Boolean(current?.listed)
  const searching =
    typeof message.searching === 'boolean'
      ? message.searching
      : Boolean(current?.searching)
  const update = listed ? readSummary(message.summary) : undefined
  const summary = listed ? (update ?? current?.summary) : undefined
  if (update?.seeds.length) {
    const previous = current?.summary
    const known = previous?.run === update.run ? previous.seeds : []
    const now = Date.now()
    for (const seed of update.seeds)
      seed.foundAt = known.find((s) => s.code === seed.code)?.foundAt ?? now
  }
  return { token, credential: digest(token), listed, title, searching, summary }
}

export function communityChange(
  prev: CommunityRecord | undefined,
  updated: CommunityRecord | undefined,
  hasSummary: boolean
): { dirty: boolean; lobby: LobbySyncMode; notifyHost: boolean } {
  const prevListed = Boolean(prev?.listed)
  const nextListed = Boolean(updated?.listed)
  const prevSearching = Boolean(prev?.searching)
  const nextSearching = Boolean(updated?.searching)
  const summaryOnly =
    Boolean(prev && updated) &&
    prev?.token === updated?.token &&
    prevListed === nextListed &&
    prev?.title === updated?.title &&
    prevSearching === nextSearching &&
    hasSummary
  const notifyHost = !summaryOnly
  if (
    prevListed !== nextListed ||
    (nextListed && prevSearching !== nextSearching)
  )
    return { dirty: true, lobby: 'toggle', notifyHost }
  if (summaryOnly) return { dirty: false, lobby: 'throttled', notifyHost }
  const dirty = Boolean(updated || prev)
  const lobby: LobbySyncMode = nextListed ? 'throttled' : 'none'
  return { dirty, lobby, notifyHost }
}

export function verifyJoinToken(
  token: string | undefined,
  community: CommunityRecord | undefined,
  openJoin: boolean
): 'open' | 'community' | null {
  if (typeof token === 'string') {
    const presented = digest(token)
    if (community && sameSecret(community.credential, presented))
      return 'community'
    return null
  }
  return openJoin ? 'open' : null
}

export function findMemberByToken<S>(
  members: Map<string, MemberRecord<S>>,
  token: string
) {
  const key = digest(token)
  let found: MemberRecord<S> | undefined
  for (const m of members.values()) if (sameSecret(m.credential, key)) found = m
  return found
}

export function buildLobbyListing<S>(
  hostOnline: boolean,
  community: CommunityRecord | undefined,
  members: Map<string, MemberRecord<S>>
) {
  if (!hostOnline || !community?.listed) return null
  let helpers = 0
  for (const m of members.values())
    if (m.peer.online && m.peer.enabled && !m.sameOwner) helpers++
  return {
    joinToken: community.token,
    title: community.title,
    helpers,
    searching: community.searching,
    summary: community.summary,
  }
}
