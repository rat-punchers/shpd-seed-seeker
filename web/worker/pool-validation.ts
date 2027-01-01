import { MAX_POOL_PACKET_SEEDS } from '../src/features/environments/pool-protocol'
import { seedToCode, validPeerId } from '../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import {
  MAX_REISSUE_PERSIST,
  MAX_REJECTOR_HASHES,
  MAX_VOLUNTEER_RATE,
  type PoolLease,
  type PoolSocketAttachment,
  type SeedRange,
} from './pool-state'
import { readProgress } from './pool-wake'
import type { CfWebSocket } from './types'

export const uint = (n: unknown, max = Number.MAX_SAFE_INTEGER): n is number =>
  typeof n === 'number' && Number.isSafeInteger(n) && n >= 0 && n <= max

export const validHash = (value: unknown): value is string =>
  typeof value === 'string' && /^[a-f0-9]{16}$/.test(value)

export const optionalHash = (value: unknown) =>
  value === undefined || validHash(value)

export const validLeaseId = (n: unknown): n is number =>
  uint(n, 2 ** 52) && n > 0

export const validRejector = (key: unknown): key is string =>
  typeof key === 'string' &&
  (/^ip:[a-f0-9]{16}$/.test(key) ||
    (key.startsWith('s:') && validPeerId(key.slice(2))))

export function validRange(raw: unknown): raw is SeedRange {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return false
  const { startSeed, endSeedExclusive } = raw as SeedRange
  return (
    uint(startSeed, TOTAL_SEEDS - 1) &&
    uint(endSeedExclusive, TOTAL_SEEDS) &&
    endSeedExclusive > startSeed &&
    endSeedExclusive - startSeed <= MAX_POOL_PACKET_SEEDS
  )
}

export function sanitizeReissue(raw: unknown): SeedRange[] {
  if (!Array.isArray(raw)) return []
  return raw
    .slice(0, MAX_REISSUE_PERSIST)
    .filter(validRange)
    .map(({ startSeed, endSeedExclusive }) => ({ startSeed, endSeedExclusive }))
}

function expected(
  range: SeedRange,
  { expectedSeed, expectedCode }: Partial<PoolLease>
) {
  if (
    uint(expectedSeed) &&
    expectedSeed >= range.startSeed &&
    expectedSeed < range.endSeedExclusive &&
    expectedCode === seedToCode(expectedSeed)
  )
    return { expectedSeed, expectedCode }
}

// Rebuild nested objects from their bounded fields. Never reserialize extra
// properties from old or corrupted hibernation attachments.
function readLease(raw: PoolLease): PoolLease | undefined {
  if (!validRange(raw)) return
  const {
    jobId,
    leaseId,
    startSeed,
    endSeedExclusive,
    issuedAt,
    expiresAt,
    canary,
    spotCheck,
    auditOf,
  } = raw
  if (
    !validPeerId(jobId) ||
    !validLeaseId(leaseId) ||
    !uint(issuedAt, Date.now()) ||
    !uint(expiresAt, issuedAt + 300_000) ||
    expiresAt <= issuedAt ||
    (canary !== undefined && typeof canary !== 'boolean')
  )
    return
  const lease: PoolLease = {
    jobId,
    leaseId,
    startSeed,
    endSeedExclusive,
    issuedAt,
    expiresAt,
  }
  if (canary) {
    const check = expected(raw, raw)
    if (!check || spotCheck !== undefined || auditOf !== undefined) return
    return { ...lease, canary: true, ...check }
  }
  if (raw.expectedSeed !== undefined || raw.expectedCode !== undefined) return
  if (spotCheck !== undefined) {
    if (!spotCheck || auditOf !== undefined) return
    const check = expected(raw, spotCheck)
    if (!check) return
    lease.spotCheck = check
  }
  if (auditOf !== undefined) {
    if (!auditOf) return
    const { volId, contributor, clientHash } = auditOf
    if (
      !validPeerId(volId) ||
      !optionalHash(contributor) ||
      !optionalHash(clientHash)
    )
      return
    lease.auditOf = { volId, contributor, clientHash }
  }
  return lease
}

function parseAttachment(
  raw: PoolSocketAttachment | null
): PoolSocketAttachment | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return
  const { kind, id, clientHash } = raw
  if (!validPeerId(id) || !optionalHash(clientHash)) return
  if (kind === 'pending') {
    if (uint(raw.connectedAt, Date.now()))
      return { kind, id, clientHash, connectedAt: raw.connectedAt }
    return
  }
  if (kind === 'searcher') {
    if (validPeerId(raw.jobId))
      return {
        kind,
        id,
        clientHash,
        jobId: raw.jobId,
        progress: readProgress(raw.progress),
      }
    return
  }
  if (kind !== 'volunteer') return
  const {
    cores,
    hasGpu,
    contributor,
    rate,
    canariesPassed,
    packetsDone,
    nextCanaryAt,
    forceCanary,
    rejectStrikes,
    rejectorHashes,
    consecutiveTimeouts,
    quarantined,
    credit,
  } = raw
  if (
    !uint(cores, 256) ||
    !cores ||
    typeof hasGpu !== 'boolean' ||
    !optionalHash(contributor) ||
    !uint(rate, MAX_VOLUNTEER_RATE) ||
    !uint(canariesPassed) ||
    !uint(packetsDone) ||
    (credit !== undefined && !uint(credit)) ||
    (nextCanaryAt !== undefined && !uint(nextCanaryAt)) ||
    (forceCanary !== undefined && typeof forceCanary !== 'boolean') ||
    (quarantined !== undefined && typeof quarantined !== 'boolean') ||
    (rejectStrikes !== undefined &&
      !uint(rejectStrikes, MAX_REJECTOR_HASHES)) ||
    (consecutiveTimeouts !== undefined && !uint(consecutiveTimeouts, 2)) ||
    (rejectorHashes !== undefined && !Array.isArray(rejectorHashes))
  )
    return
  const lease = raw.lease !== undefined ? readLease(raw.lease) : undefined
  if (raw.lease !== undefined && !lease) return
  return {
    kind,
    id,
    clientHash,
    cores,
    hasGpu,
    contributor,
    rate,
    canariesPassed,
    packetsDone,
    nextCanaryAt,
    forceCanary,
    rejectStrikes,
    consecutiveTimeouts,
    quarantined,
    credit,
    lease,
    rejectorHashes: rejectorHashes
      ?.slice(0, MAX_REJECTOR_HASHES)
      .filter(validRejector),
  }
}

export function readPoolAttachment(
  ws: CfWebSocket
): PoolSocketAttachment | undefined {
  try {
    return parseAttachment(
      ws.deserializeAttachment() as PoolSocketAttachment | null
    )
  } catch {
    return undefined
  }
}
