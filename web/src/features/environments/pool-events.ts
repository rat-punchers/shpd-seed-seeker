import { isNativeHost, nativeApi } from '../../engine/native-host'
import { TOTAL_SEEDS } from '../search/traversal'
import { count, isRecord, parseFrame, plainError } from './client-frames'
import {
  canonicalizePoolQuery,
  fetchPoolStatus as fetchStatus,
  MAX_PACKET_MATCHES,
  MAX_POOL_PACKET_SEEDS,
  type PoolSearcherEvent,
  type PoolStatusSnapshot,
  type PoolVolunteerEvent,
} from './pool-protocol'
import { parseMatches, validPeerId } from './protocol'

const validRate = (n: unknown): n is number =>
  typeof n === 'number' && n >= 0 && n <= Number.MAX_SAFE_INTEGER

export async function fetchPoolStatus(origin?: string, signal?: AbortSignal) {
  let snapshot: PoolStatusSnapshot | null
  if (isNativeHost()) {
    try {
      const raw = await nativeApi<Partial<PoolStatusSnapshot> | null>(
        'pool-status',
        undefined,
        signal
      )
      if (!raw || typeof raw.volunteers !== 'number') return null
      const {
        activeHelpers = 0,
        searches = 0,
        rate = 0,
        packetMs = 60_000,
      } = raw
      snapshot = {
        volunteers: raw.volunteers,
        activeHelpers,
        searches,
        rate,
        packetMs,
      }
    } catch {
      return null
    }
  } else {
    snapshot = await fetchStatus(origin, signal)
  }
  if (!snapshot) return null
  const { volunteers, activeHelpers, searches, rate, packetMs } = snapshot
  return count(volunteers) &&
    count(activeHelpers) &&
    count(searches) &&
    validRate(rate) &&
    count(packetMs) &&
    packetMs > 0
    ? snapshot
    : null
}

export function validChallenge(
  value: unknown
): value is { challenge: string; bits: number } {
  return (
    isRecord(value) &&
    typeof value.challenge === 'string' &&
    value.challenge.length > 0 &&
    value.challenge.length <= 256 &&
    count(value.bits, 24) &&
    value.bits > 0
  )
}

type LeaseReply<T> = { type: T; jobId: string; leaseId: number }

export function volunteerEvent(
  raw: string
): PoolVolunteerEvent | LeaseReply<'failed'> | undefined {
  const msg = parseFrame(raw)
  if (!msg) return
  const { type, volunteers, searches, packetMs, id, jobId, leaseId } = msg
  if (type === 'error') return { type, message: plainError(msg.message) }
  if (type === 'idle' && count(volunteers)) return { type, volunteers }
  if (
    type === 'welcome' &&
    validPeerId(id) &&
    count(volunteers) &&
    count(searches) &&
    count(packetMs) &&
    packetMs > 0
  )
    return { type, id, volunteers, searches, packetMs }
  if (!validPeerId(jobId)) return
  if (type === 'cancel') return { type, jobId }
  if (type !== 'work' || !count(leaseId) || !leaseId) return
  const { startSeed, endSeedExclusive, queryJson } = msg
  const failed = { type: 'failed', jobId, leaseId } as const
  if (
    !count(startSeed, TOTAL_SEEDS - 1) ||
    !count(endSeedExclusive, TOTAL_SEEDS) ||
    endSeedExclusive <= startSeed ||
    endSeedExclusive - startSeed > MAX_POOL_PACKET_SEEDS
  )
    return failed
  const work = { type, jobId, leaseId, startSeed, endSeedExclusive } as const
  if (queryJson === undefined) return work
  if (typeof queryJson !== 'string') return failed
  const query = canonicalizePoolQuery(queryJson)
  return query.ok ? { ...work, queryJson: query.queryJson } : failed
}

export function searcherEvent(
  raw: string
): PoolSearcherEvent | LeaseReply<'reject'> | undefined {
  const msg = parseFrame(raw)
  if (!msg) return
  const { type, jobId, volunteers, helpers, rate, leaseId, tested } = msg
  if (type === 'error') return { type, message: plainError(msg.message) }
  if (!validPeerId(jobId)) return
  if (type === 'accepted' && count(volunteers))
    return { type, jobId, volunteers }
  if (!count(helpers) || !validRate(rate)) return
  if (type === 'status' && count(volunteers))
    return { type, jobId, volunteers, helpers, rate }
  if (
    type !== 'batch' ||
    !count(leaseId) ||
    !leaseId ||
    !count(tested, MAX_POOL_PACKET_SEEDS)
  )
    return
  // Spot checks can forward new matches without crediting any additional seeds.
  const cap = tested ? Math.min(tested, MAX_PACKET_MATCHES) : MAX_PACKET_MATCHES
  const matches = parseMatches(msg.matches, 0, TOTAL_SEEDS, cap)
  if (!matches) return { type: 'reject', jobId, leaseId }
  return { type, jobId, leaseId, tested, helpers, rate, matches }
}
