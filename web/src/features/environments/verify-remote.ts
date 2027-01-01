import type { ParsedSeed } from '../../engine/types'
import { verifyMatchesSync } from '../../engine/wasm'
import { RESULT_CAP } from '../search/coordinator-state'
import { TOTAL_SEEDS } from '../search/traversal'
import { type Environment, parseMatches, type Report } from './protocol'
import type { Lease } from './ranges'

const VERIFY_CHUNK_SIZE = 16
/** Work slots a browser controller drives across a whole public room. */
export const MAX_PUBLIC_REMOTE_SLOTS = 256

/** Bound verification by the outstanding contiguous prefix and result budget. */
export function validRemoteProgress(
  lease: Lease,
  { from, to, matches }: Extract<Report, { type: 'progress' }>
) {
  return (
    from === lease.cursor &&
    Number.isSafeInteger(from) &&
    from >= 0 &&
    Number.isSafeInteger(to) &&
    to > from &&
    to <= lease.range.endSeedExclusive &&
    to <= TOTAL_SEEDS &&
    parseMatches(matches, from, to, RESULT_CAP) !== undefined
  )
}

function verifyChunk(queryJson: string, subset: ParsedSeed[]): boolean {
  const verified = verifyMatchesSync(queryJson, subset)
  if (verified.length !== subset.length) return false
  return verified.every(
    (match, i) =>
      match.value === subset[i]?.value &&
      match.code === subset[i]?.code &&
      (match.selectedTrinket ?? null) === (subset[i]?.selectedTrinket ?? null)
  )
}

/**
 * Re-verifies every match reported by a remote helper locally using the
 * authoritative WASM engine. Probes first/middle/last first so a large fake
 * batch fails immediately instead of stalling the UI thread.
 */
export function remoteMatchesValid(
  queryJson: string,
  reported: ParsedSeed[]
): boolean {
  if (!Array.isArray(reported) || reported.length > RESULT_CAP) return false
  if (!reported.length) return true
  try {
    if (reported.length <= VERIFY_CHUNK_SIZE)
      return verifyChunk(queryJson, reported)
    const mid = Math.floor(reported.length / 2)
    const last = reported.length - 1
    const probeIdx = new Set([0, mid, last])
    const probe = [...probeIdx].map((i) => reported[i] as ParsedSeed)
    if (!verifyChunk(queryJson, probe)) return false
    const rest = reported.filter((_, i) => !probeIdx.has(i))
    for (let i = 0; i < rest.length; i += VERIFY_CHUNK_SIZE) {
      if (!verifyChunk(queryJson, rest.slice(i, i + VERIFY_CHUNK_SIZE)))
        return false
    }
    return true
  } catch {
    return false
  }
}

export interface PeerSlotContext {
  peers: readonly Environment[]
  publicRoom: boolean
  maxPublicSlots: number
  queryTooLarge: boolean
  slots: Map<string, number>
  meters: Map<string, { read(active: boolean): unknown }>
  sizes: Map<string, unknown>
  errors: Map<string, string>
  quarantined: Set<string>
  localId: string
  makeMeter: () => { read(active: boolean): unknown }
}

/** Splits a total between peers: small ones get all they offer, the rest share
 * what is left evenly, so nobody can crowd out the others by joining first. */
export function shareSlots(offers: Map<string, number>, total: number) {
  const shares = new Map<string, number>()
  const order = [...offers].sort(([, a], [, b]) => a - b)
  let left = total
  for (const [i, [id, offer]] of order.entries()) {
    const share = Math.min(
      offer,
      Math.max(1, Math.floor(left / (order.length - i)))
    )
    if (left < share) break
    shares.set(id, share)
    left -= share
  }
  return shares
}

export function syncRemotePeers(ctx: PeerSlotContext) {
  const offers = new Map<string, number>()
  for (const peer of ctx.peers) {
    if (!peer.online || !peer.enabled) continue
    if (ctx.queryTooLarge) {
      if (!ctx.meters.has(peer.id)) ctx.meters.set(peer.id, ctx.makeMeter())
      ctx.errors.set(peer.id, 'Query too large')
    }
    if (ctx.quarantined.has(peer.id)) continue
    offers.set(
      peer.id,
      ctx.publicRoom ? Math.min(peer.workers, ctx.maxPublicSlots) : peer.workers
    )
  }
  const shares = ctx.publicRoom
    ? shareSlots(offers, MAX_PUBLIC_REMOTE_SLOTS)
    : offers
  // Keep the roster's order, which decides who is assigned work first.
  for (const id of offers.keys()) {
    const share = shares.get(id)
    if (share) ctx.slots.set(id, share)
  }
}

export function pruneDepartedPeers(
  ctx: Pick<
    PeerSlotContext,
    'peers' | 'localId' | 'meters' | 'sizes' | 'errors' | 'quarantined'
  >,
  active: Iterable<Lease>
) {
  const live = new Set(ctx.peers.map((p) => p.id))
  const busy = new Set(Array.from(active, (l) => l.id))
  const keep = (id: string) =>
    id === ctx.localId || live.has(id) || busy.has(id)
  for (const id of [...ctx.meters.keys()]) if (!keep(id)) ctx.meters.delete(id)
  for (const id of [...ctx.errors.keys()]) if (!keep(id)) ctx.errors.delete(id)
  for (const id of [...ctx.quarantined])
    if (!keep(id)) ctx.quarantined.delete(id)
  for (const key of [...ctx.sizes.keys()]) {
    const slash = key.lastIndexOf('/')
    if (slash > 0 && !keep(key.slice(0, slash))) ctx.sizes.delete(key)
  }
}

export function summarizeContributions<T extends { rate: number }>(
  meters: ReadonlyMap<string, { read(active: boolean): T }>,
  activeLeases: Iterable<Lease>,
  errors: ReadonlyMap<string, string>,
  stopped: boolean,
  guildRate: number
) {
  const active = new Set(Array.from(activeLeases, (l) => l.id))
  const byId = Object.fromEntries(
    Array.from(meters, ([id, meter]) => [
      id,
      {
        ...meter.read(active.has(id)),
        active: active.has(id),
        error: stopped ? undefined : errors.get(id),
      },
    ])
  )
  let rate = guildRate
  for (const item of Object.values(byId)) rate += item.rate
  return { byId, rate, waiting: !stopped && !active.size && !guildRate }
}
