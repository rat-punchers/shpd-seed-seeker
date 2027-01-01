import { validTime } from '../scripts/cluster/activity-snapshot'
import { validClientHash } from '../scripts/cluster/hub-state'
import { restoreSummary } from '../scripts/cluster/public-summary'
import type { Contribution } from '../src/features/environments/community'
import {
  MAX_WORKERS,
  type PublicSearchListing,
  validRoom,
  validTitle,
  validToken,
} from '../src/features/environments/protocol'
import type { PublicBoard } from './board'
import { validCredits } from './board-helpers'

export const MAX_LISTINGS = 100
export const MAX_ROOMS_PER_OWNER = 2
export const MAX_FINDS_PER_ROOM_PER_MIN = 4
export const MAX_FINDS_PER_OWNER_PER_MIN = 4
export const MAX_FINDS_PER_OWNER_PER_HOUR = 30
export const FIND_WINDOW_MS = 60_000
export const OWNER_FIND_WINDOW_MS = 60 * 60_000
export const MAX_FIND_BUCKETS = 256

export type UpsertBody = Omit<PublicSearchListing, 'updatedAt'> & {
  credits?: Contribution[]
  shpdVersion?: string
  ownerHash?: string
}

export function parseUpsertBody(raw: unknown): UpsertBody | null {
  const b = raw && typeof raw === 'object' ? (raw as Partial<UpsertBody>) : null
  if (
    !b ||
    !validRoom(b.room) ||
    !validToken(b.joinToken ?? '') ||
    !validTitle(b.title) ||
    typeof b.helpers !== 'number' ||
    !Number.isInteger(b.helpers) ||
    b.helpers < 0 ||
    b.helpers > MAX_WORKERS ||
    (b.credits !== undefined && !validCredits(b.credits)) ||
    typeof b.searching !== 'boolean'
  )
    return null
  return b as UpsertBody
}

export interface RemoveBody {
  room: string
  credits?: Contribution[]
}

export function parseRemoveBody(raw: unknown): RemoveBody | null {
  const b = raw && typeof raw === 'object' ? (raw as Partial<RemoveBody>) : null
  if (
    !b ||
    !validRoom(b.room) ||
    (b.credits !== undefined && !validCredits(b.credits))
  )
    return null
  return b as RemoveBody
}

export function parseCreditBody(
  raw: unknown
): { credits: Contribution[]; rate?: number } | null {
  const b =
    raw && typeof raw === 'object'
      ? (raw as { credits?: unknown; rate?: unknown })
      : null
  if (!b || !validCredits(b.credits)) return null
  const rate =
    typeof b.rate === 'number' && Number.isFinite(b.rate) && b.rate > 0
      ? b.rate
      : undefined
  return { credits: b.credits, rate }
}

export { validClientHash }

export function readOwnerHash(request: Request, bodyHash: unknown) {
  const raw =
    request.headers.get('x-client-hash') ??
    (typeof bodyHash === 'string' ? bodyHash : null)
  return validClientHash(raw) ? raw : undefined
}

export function restoreFindMap(
  raw?: Record<string, number[]>,
  byOwner = false,
  hourly = false
): Map<string, number[]> {
  const map = new Map<string, number[]>()
  if (!raw || typeof raw !== 'object') return map
  for (const [key, times] of Object.entries(raw)) {
    if (map.size >= MAX_FIND_BUCKETS) break
    if (
      !Array.isArray(times) ||
      !(byOwner ? validClientHash(key) : validRoom(key))
    )
      continue
    const limit = hourly
      ? MAX_FINDS_PER_OWNER_PER_HOUR
      : byOwner
        ? MAX_FINDS_PER_OWNER_PER_MIN
        : MAX_FINDS_PER_ROOM_PER_MIN
    const clean = times.slice(-limit).filter((t) => validTime(t, Date.now()))
    if (clean.length) map.set(key, clean)
  }
  return map
}

export function pruneFindMap(
  map: Map<string, number[]>,
  now: number,
  windowMs = FIND_WINDOW_MS
): boolean {
  let changed = false
  for (const [key, times] of map) {
    const kept = times.filter((t) => now - t < windowMs)
    if (kept.length !== times.length) changed = true
    if (kept.length) map.set(key, kept)
    else map.delete(key)
  }
  return changed
}

function hasFindCapacity(
  map: Map<string, number[]>,
  key: string,
  now: number,
  windowMs = FIND_WINDOW_MS
) {
  if (map.has(key) || map.size < MAX_FIND_BUCKETS) return true
  pruneFindMap(map, now, windowMs)
  return map.size < MAX_FIND_BUCKETS
}

function recordFindTimes(
  map: Map<string, number[]>,
  key: string,
  recent: number[],
  count: number,
  now: number
) {
  for (let i = 0; i < count; i++) recent.push(now)
  map.set(key, recent)
}

export function recordLobbyFinds(
  board: PublicBoard,
  roomFindTimes: Map<string, number[]>,
  ownerFindTimes: Map<string, number[]>,
  roomOwners: Map<string, string>,
  listing: PublicSearchListing,
  previous: PublicSearchListing['summary'],
  ownerHash: string | undefined,
  now: number,
  ownerHourTimes?: Map<string, number[]>
): boolean {
  const { summary } = listing
  if (!summary?.seeds.length) return false
  const newSeeds =
    previous?.run === summary.run
      ? summary.seeds.filter(
          (s) => !previous.seeds.some((p) => p.code === s.code)
        )
      : summary.seeds
  if (!newSeeds.length) return false
  const roomRecent = (roomFindTimes.get(listing.room) ?? []).filter(
    (t) => now - t < FIND_WINDOW_MS
  )
  const roomAllow = Math.max(0, MAX_FINDS_PER_ROOM_PER_MIN - roomRecent.length)
  const owner = ownerHash ?? roomOwners.get(listing.room)
  const ownerRecent = owner
    ? (ownerFindTimes.get(owner) ?? []).filter((t) => now - t < FIND_WINDOW_MS)
    : undefined
  const ownerHour =
    owner && ownerHourTimes
      ? (ownerHourTimes.get(owner) ?? []).filter(
          (t) => now - t < OWNER_FIND_WINDOW_MS
        )
      : undefined
  const ownerMinAllow = ownerRecent
    ? Math.max(0, MAX_FINDS_PER_OWNER_PER_MIN - ownerRecent.length)
    : roomAllow
  const ownerHourAllow = ownerHour
    ? Math.max(0, MAX_FINDS_PER_OWNER_PER_HOUR - ownerHour.length)
    : roomAllow
  const accepted = newSeeds.slice(
    0,
    Math.min(roomAllow, ownerMinAllow, ownerHourAllow)
  )
  if (
    !accepted.length ||
    !hasFindCapacity(roomFindTimes, listing.room, now) ||
    (owner && !hasFindCapacity(ownerFindTimes, owner, now)) ||
    (owner &&
      ownerHourTimes &&
      !hasFindCapacity(ownerHourTimes, owner, now, OWNER_FIND_WINDOW_MS))
  )
    return false
  const inserted = board.remember(
    { title: listing.title, summary: { ...summary, seeds: accepted } },
    now
  )
  recordFindTimes(roomFindTimes, listing.room, roomRecent, accepted.length, now)
  if (owner && ownerRecent)
    recordFindTimes(ownerFindTimes, owner, ownerRecent, accepted.length, now)
  if (owner && ownerHourTimes && ownerHour)
    recordFindTimes(ownerHourTimes, owner, ownerHour, accepted.length, now)
  return inserted
}

export function evictExcessListing(
  entries: Map<string, PublicSearchListing>,
  owners: Map<string, string>,
  newestRoom: string
): boolean {
  if (entries.size <= MAX_LISTINGS) return false
  const victim = [...entries.values()].sort(
    (a, b) =>
      Number(a.searching) - Number(b.searching) ||
      a.helpers - b.helpers ||
      a.updatedAt - b.updatedAt ||
      Number(a.room === newestRoom) - Number(b.room === newestRoom)
  )[0]
  if (victim) {
    entries.delete(victim.room)
    owners.delete(victim.room)
    return true
  }
  return false
}

export function sortedListings(
  entries: Iterable<PublicSearchListing>
): PublicSearchListing[] {
  return [...entries].sort((a, b) => {
    if (a.searching !== b.searching) return a.searching ? -1 : 1
    if (a.helpers !== b.helpers) return a.helpers - b.helpers
    return b.updatedAt - a.updatedAt
  })
}

export function restoreListings(
  saved?: Record<string, PublicSearchListing>,
  owners?: Record<string, string>
) {
  const entries = new Map<string, PublicSearchListing>()
  const roomOwners = new Map<string, string>()
  const now = Date.now()
  if (saved && typeof saved === 'object') {
    for (const [room, row] of Object.entries(saved)) {
      if (entries.size >= MAX_LISTINGS) break
      if (
        !parseUpsertBody(row) ||
        room !== row.room ||
        !validTime(row.updatedAt, now)
      )
        continue
      const owner = owners?.[room]
      if (validClientHash(owner)) roomOwners.set(room, owner)
      entries.set(room, {
        room,
        joinToken: row.joinToken,
        title: row.title.normalize('NFC').trim(),
        helpers: row.helpers,
        searching: row.searching,
        updatedAt: row.updatedAt,
        summary: restoreSummary(row.summary, now),
      })
    }
  }
  return { entries, roomOwners }
}
