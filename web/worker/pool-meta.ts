import { POW_TTL_MS } from '../src/features/environments/pool-pow'
import { MAX_PACKET_MATCHES } from '../src/features/environments/pool-protocol'
import { validPeerId } from '../src/features/environments/protocol'
import {
  MAX_REJECTOR_ENTRIES,
  MAX_SPENT_SALTS,
  type PoolGuards,
} from './pool-canaries'
import {
  LEASE_RECEIPT_TTL_MS,
  type LeaseReceipt,
  MAX_CREDITS,
  MAX_PERSISTED_RECEIPTS,
  MAX_POOL_JOBS,
  MAX_QUARANTINED,
  MAX_REJECTOR_HASHES,
  QUARANTINE_TTL_MS,
  type StoredPoolJob,
  type StoredPoolMeta,
} from './pool-state'
import {
  optionalHash,
  uint,
  validHash,
  validLeaseId,
  validRange,
  validRejector,
} from './pool-validation'

function pairs<K, V>(
  raw: Array<[K, V]> | undefined,
  max: number
): Array<[K, V]> {
  if (!Array.isArray(raw)) return []
  return raw
    .slice(0, max)
    .filter((entry) => Array.isArray(entry) && entry.length === 2)
}

function readReceipt(raw: LeaseReceipt, now: number): LeaseReceipt | undefined {
  if (!validRange(raw)) return
  const {
    volId,
    contributor,
    clientHash,
    jobId,
    startSeed,
    endSeedExclusive,
    matchCount,
    tested,
    computeMs,
    at,
    expiresAt,
  } = raw
  const length = endSeedExclusive - startSeed
  if (
    !validPeerId(volId) ||
    !validPeerId(jobId) ||
    !optionalHash(contributor) ||
    !optionalHash(clientHash) ||
    !uint(matchCount, Math.min(length, MAX_PACKET_MATCHES)) ||
    !matchCount ||
    (tested !== 0 && tested !== length) ||
    !uint(computeMs, 60_000) ||
    !uint(at, now) ||
    !uint(expiresAt, at + LEASE_RECEIPT_TTL_MS) ||
    expiresAt <= now
  )
    return
  return {
    volId,
    contributor,
    clientHash,
    jobId,
    startSeed,
    endSeedExclusive,
    matchCount,
    tested,
    computeMs,
    at,
    expiresAt,
  }
}

// Only bounded ASCII identifiers, safe integers and fixed-shape records enter
// meta. At all caps combined this stays below 1 MiB (SQLite DO limit 2 MiB).
export function readPoolMeta(
  raw: Partial<StoredPoolMeta>,
  now: number
): StoredPoolMeta {
  const ids = Array.isArray(raw.jobIds)
    ? raw.jobIds.slice(0, MAX_POOL_JOBS)
    : []
  const jobIds = [...new Set(ids.filter(validPeerId))]
  const credits = pairs(raw.credits, MAX_CREDITS).filter(
    ([id, n]) => validHash(id) && uint(n) && n > 0
  )
  const spentSalts = pairs(raw.spentSalts, MAX_SPENT_SALTS).filter(
    ([salt, exp]) =>
      typeof salt === 'string' &&
      /^[0-9a-f]{24}$/.test(salt) &&
      uint(exp, now + POW_TTL_MS + 10_000) &&
      exp > now
  )
  const quarantined = pairs(raw.quarantined, MAX_QUARANTINED).filter(
    ([key, exp]) =>
      typeof key === 'string' &&
      /^(ip|c):[0-9a-f]{16}$/.test(key) &&
      uint(exp, now + QUARANTINE_TTL_MS) &&
      exp > now
  )
  const receipts: Array<[number, LeaseReceipt]> = []
  let nextLease = validLeaseId(raw.nextLease) ? raw.nextLease : 1
  for (const [id, value] of pairs(raw.receipts, MAX_PERSISTED_RECEIPTS)) {
    if (!validLeaseId(id)) continue
    const receipt = readReceipt(value, now)
    if (!receipt || !jobIds.includes(receipt.jobId)) continue
    receipts.push([id, receipt])
    nextLease = Math.max(nextLease, id + 1)
  }
  const rejectors: Array<[string, string[]]> = []
  for (const [id, keys] of pairs(raw.rejectors, MAX_REJECTOR_ENTRIES)) {
    if (!validPeerId(id) || !Array.isArray(keys)) continue
    const list = keys.slice(0, MAX_REJECTOR_HASHES).filter(validRejector)
    if (list.length) rejectors.push([id, list])
  }
  const lastCreditFlush = raw.lastCreditFlush
  return {
    nextLease,
    jobIds,
    ...(credits.length ? { credits } : {}),
    ...(spentSalts.length ? { spentSalts } : {}),
    ...(receipts.length ? { receipts } : {}),
    ...(quarantined.length ? { quarantined } : {}),
    ...(rejectors.length ? { rejectors } : {}),
    ...(uint(lastCreditFlush, now) && lastCreditFlush
      ? { lastCreditFlush }
      : {}),
  }
}

export function buildStoredMeta(
  nextLease: number,
  jobs: StoredPoolJob[],
  credits: Array<[string, number]>,
  guards: PoolGuards,
  lastCreditFlush: number,
  now: number
): StoredPoolMeta {
  return readPoolMeta(
    {
      nextLease,
      jobIds: jobs.map((job) => job.jobId),
      credits,
      spentSalts: [...guards.spentSalts],
      receipts: guards.exportReceipts(now),
      quarantined: [...guards.quarantined],
      rejectors: guards.exportRejectors(),
      lastCreditFlush,
    },
    now
  )
}
