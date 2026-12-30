import type { Contribution } from '../src/features/environments/community'
import {
  type PublicSearchListing,
  validRoom,
  validTitle,
  validToken,
} from '../src/features/environments/protocol'
import type { PublicBoard } from './board'

export const MAX_LISTINGS = 100
export const MAX_ROOMS_PER_OWNER = 2
export const MAX_FINDS_PER_ROOM_PER_MIN = 6
export const MAX_FINDS_PER_OWNER_PER_MIN = 12
export const FIND_WINDOW_MS = 60_000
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
    !Number.isInteger(b.helpers) ||
    (b.helpers as number) < 0 ||
    typeof b.searching !== 'boolean'
  )
    return null
  return b as UpsertBody
}

export function readOwnerHash(request: Request, bodyHash: unknown) {
  const raw =
    request.headers.get('x-client-hash') ??
    (typeof bodyHash === 'string' ? bodyHash : null)
  return raw && raw.length > 0 && raw.length <= 128 ? raw : undefined
}

export function restoreFindMap(
  raw?: Record<string, number[]>
): Map<string, number[]> {
  const map = new Map<string, number[]>()
  if (!raw || typeof raw !== 'object') return map
  for (const [key, times] of Object.entries(raw)) {
    if (map.size >= MAX_FIND_BUCKETS) break
    if (!Array.isArray(times)) continue
    const clean = times.filter(
      (t) => typeof t === 'number' && Number.isFinite(t)
    )
    if (clean.length) map.set(key, clean.slice(-MAX_FINDS_PER_OWNER_PER_MIN))
  }
  return map
}

export function pruneFindMap(map: Map<string, number[]>, now: number): boolean {
  let changed = false
  for (const [key, times] of map) {
    const kept = times.filter((t) => now - t < FIND_WINDOW_MS)
    if (kept.length !== times.length) changed = true
    if (kept.length) map.set(key, kept)
    else map.delete(key)
  }
  return changed
}

function recordFindTimes(
  map: Map<string, number[]>,
  key: string,
  recent: number[],
  count: number,
  now: number
) {
  for (let i = 0; i < count; i++) recent.push(now)
  if (!map.has(key) && map.size >= MAX_FIND_BUCKETS) {
    const oldest = map.keys().next().value
    if (oldest !== undefined) map.delete(oldest)
  }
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
  now: number
) {
  const { summary } = listing
  if (!summary?.seeds.length) return
  const newSeeds =
    previous?.run === summary.run
      ? summary.seeds.filter(
          (s) => !previous.seeds.some((p) => p.code === s.code)
        )
      : summary.seeds
  if (!newSeeds.length) return
  const roomRecent = (roomFindTimes.get(listing.room) ?? []).filter(
    (t) => now - t < FIND_WINDOW_MS
  )
  const roomAllow = Math.max(0, MAX_FINDS_PER_ROOM_PER_MIN - roomRecent.length)
  const owner = ownerHash ?? roomOwners.get(listing.room)
  const ownerRecent = owner
    ? (ownerFindTimes.get(owner) ?? []).filter((t) => now - t < FIND_WINDOW_MS)
    : undefined
  const ownerAllow = ownerRecent
    ? Math.max(0, MAX_FINDS_PER_OWNER_PER_MIN - ownerRecent.length)
    : roomAllow
  const accepted = newSeeds.slice(0, Math.min(roomAllow, ownerAllow))
  if (!accepted.length) return
  board.remember(
    { title: listing.title, summary: { ...summary, seeds: accepted } },
    now
  )
  recordFindTimes(roomFindTimes, listing.room, roomRecent, accepted.length, now)
  if (owner && ownerRecent)
    recordFindTimes(ownerFindTimes, owner, ownerRecent, accepted.length, now)
}

export function evictExcessListing(
  entries: Map<string, PublicSearchListing>,
  owners: Map<string, string>,
  newestRoom: string
) {
  if (entries.size <= MAX_LISTINGS) return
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
  }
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
