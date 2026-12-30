import { randomBytes, randomInt } from 'node:crypto'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import {
  type LeaseReceipt,
  MAX_LEASE_RECEIPTS,
  MAX_PERSISTED_RECEIPTS,
  MAX_QUARANTINED,
  type PoolLease,
  QUARANTINE_TTL_MS,
  readPoolAttachment,
} from './pool-state'
import { type CfWebSocket, type DurableObjectState, safeClose } from './types'

export interface CanaryCase {
  readonly queryJson: string
  readonly expectedSeed: number
  readonly expectedCode: string
}

const CANARY_WINDOW_SEEDS = 64
const MAX_SPENT_SALTS = 4_096
const MAX_REJECTOR_ENTRIES = 512
const FAILURE_WINDOW_MS = 30_000

/** Exact SHPD base-26 seed encoder matching `DungeonSeed::to_code`. */
export function seedToCode(seed: number): string {
  let value = seed
  const chars = new Array<string>(9)
  for (let i = 8; i >= 0; i--) {
    chars[i] = String.fromCharCode(65 + (value % 26))
    value = Math.floor(value / 26)
  }
  return `${chars[0]}${chars[1]}${chars[2]}-${chars[3]}${chars[4]}${chars[5]}-${chars[6]}${chars[7]}${chars[8]}`
}

/**
 * Verified SHPD v4.0.4 floor-1 canary cases.
 * Disguised on the wire with random 16-hex job IDs and randomized 64-seed
 * windows; `canary`, `expectedSeed`, and `expectedCode` stay strictly server-side.
 */
export const CANARY_CASES: readonly CanaryCase[] = [
  {
    queryJson: JSON.stringify({
      max_depth: 1,
      requirements: [{ item: 'throwing_spear', upgrade: { at_least: 2 } }],
    }),
    expectedSeed: 0,
    expectedCode: seedToCode(0),
  },
  {
    queryJson: JSON.stringify({
      max_depth: 1,
      requirements: [{ item: 'wand_transfusion' }],
    }),
    expectedSeed: 209_956_136_344,
    expectedCode: seedToCode(209_956_136_344),
  },
  {
    queryJson: JSON.stringify({
      max_depth: 1,
      requirements: [{ item: 'wand_disintegration' }],
    }),
    expectedSeed: 217_811_744_263,
    expectedCode: seedToCode(217_811_744_263),
  },
  {
    queryJson: JSON.stringify({
      max_depth: 1,
      requirements: [{ item: 'fishing_spear', upgrade: { at_least: 1 } }],
    }),
    expectedSeed: 2_180_488_677_476,
    expectedCode: seedToCode(2_180_488_677_476),
  },
]

export function pickCanaryLease(
  leaseId: number,
  now: number,
  packetMs: number
): { lease: PoolLease; queryJson: string } {
  const chosen = CANARY_CASES[randomInt(CANARY_CASES.length)] ?? CANARY_CASES[0]
  if (!chosen) throw new Error('No canary cases configured')
  const offset = randomInt(CANARY_WINDOW_SEEDS)
  const maxStart = Math.max(0, TOTAL_SEEDS - CANARY_WINDOW_SEEDS)
  const startSeed = Math.max(
    0,
    Math.min(maxStart, chosen.expectedSeed - offset)
  )
  const lease: PoolLease = {
    jobId: randomBytes(8).toString('hex'),
    leaseId,
    startSeed,
    endSeedExclusive: startSeed + CANARY_WINDOW_SEEDS,
    issuedAt: now,
    expiresAt: now + Math.max(30_000, packetMs * 2),
    canary: true,
    expectedSeed: chosen.expectedSeed,
    expectedCode: chosen.expectedCode,
  }
  return { lease, queryJson: chosen.queryJson }
}

/** Bounded anti-abuse trackers for PoolHub: PoW salts, receipts, quarantine, rejectors. */
export class PoolGuards {
  readonly leaseReceipts = new Map<number, LeaseReceipt>()
  readonly spentSalts = new Map<string, number>()
  readonly quarantined = new Map<string, number>()
  readonly rejectors = new Map<string, Set<string>>()
  private readonly failureTimes = new WeakMap<CfWebSocket, number[]>()

  clear() {
    this.leaseReceipts.clear()
    this.spentSalts.clear()
    this.quarantined.clear()
    this.rejectors.clear()
  }

  restoreSalts(entries: Array<[string, number]> | undefined, now: number) {
    if (!Array.isArray(entries)) return
    for (const [salt, expiresAt] of entries) {
      if (
        typeof salt === 'string' &&
        typeof expiresAt === 'number' &&
        expiresAt > now
      )
        this.spentSalts.set(salt, expiresAt)
    }
  }

  isSaltSpent(salt: string, now: number): boolean {
    const expiresAt = this.spentSalts.get(salt)
    if (expiresAt === undefined) return false
    if (expiresAt <= now) {
      this.spentSalts.delete(salt)
      return false
    }
    return true
  }

  consumeSalt(salt: string, expiresAt: number, now: number) {
    this.spentSalts.set(salt, expiresAt)
    if (this.spentSalts.size > MAX_SPENT_SALTS) this.pruneSalts(now)
  }

  recordReceipt(leaseId: number, receipt: LeaseReceipt) {
    this.leaseReceipts.set(leaseId, receipt)
    while (this.leaseReceipts.size > MAX_LEASE_RECEIPTS) {
      const oldest = this.leaseReceipts.keys().next().value
      if (oldest === undefined) break
      this.leaseReceipts.delete(oldest)
    }
  }

  restoreReceipts(
    entries: Array<[number, LeaseReceipt]> | undefined,
    now: number
  ) {
    if (!Array.isArray(entries)) return
    for (const [leaseId, rec] of entries) {
      if (
        Number.isSafeInteger(leaseId) &&
        rec &&
        typeof rec.volId === 'string' &&
        typeof rec.jobId === 'string' &&
        typeof rec.expiresAt === 'number' &&
        rec.expiresAt > now
      )
        this.leaseReceipts.set(leaseId, rec)
    }
  }

  exportReceipts(now: number): Array<[number, LeaseReceipt]> {
    for (const [id, rec] of this.leaseReceipts)
      if (rec.expiresAt <= now) this.leaseReceipts.delete(id)
    const all = [...this.leaseReceipts]
    return all.length > MAX_PERSISTED_RECEIPTS
      ? all.slice(all.length - MAX_PERSISTED_RECEIPTS)
      : all
  }

  quarantine(
    contributor: string | undefined,
    clientHash: string | undefined,
    now: number
  ) {
    const exp = now + QUARANTINE_TTL_MS
    if (contributor) this.quarantined.set(`c:${contributor}`, exp)
    if (clientHash) this.quarantined.set(`ip:${clientHash}`, exp)
    if (this.quarantined.size > MAX_QUARANTINED) this.pruneQuarantined(now)
  }

  isQuarantined(
    contributor: string | undefined,
    clientHash: string | undefined,
    now: number
  ): boolean {
    const keys: string[] = []
    if (contributor) keys.push(`c:${contributor}`)
    if (clientHash) keys.push(`ip:${clientHash}`)
    for (const key of keys) {
      const exp = this.quarantined.get(key)
      if (exp === undefined) continue
      if (exp <= now) this.quarantined.delete(key)
      else return true
    }
    return false
  }

  restoreQuarantined(
    entries: Array<[string, number]> | undefined,
    now: number
  ) {
    if (!Array.isArray(entries)) return
    for (const [key, exp] of entries)
      if (typeof key === 'string' && typeof exp === 'number' && exp > now)
        this.quarantined.set(key, exp)
  }

  pruneQuarantined(now: number) {
    for (const [k, exp] of this.quarantined)
      if (exp <= now) this.quarantined.delete(k)
    while (this.quarantined.size > MAX_QUARANTINED) {
      const oldest = this.quarantined.keys().next().value
      if (!oldest) break
      this.quarantined.delete(oldest)
    }
  }

  recordRejector(volId: string, rejectorKey: string): number {
    let set = this.rejectors.get(volId)
    if (!set) {
      set = new Set()
      this.rejectors.set(volId, set)
    }
    set.add(rejectorKey)
    while (this.rejectors.size > MAX_REJECTOR_ENTRIES) {
      const oldest = this.rejectors.keys().next().value
      if (!oldest) break
      this.rejectors.delete(oldest)
    }
    return set.size
  }

  restoreRejectors(entries: Array<[string, string[]]> | undefined) {
    if (!Array.isArray(entries)) return
    for (const [volId, list] of entries) {
      if (typeof volId === 'string' && Array.isArray(list) && list.length)
        this.rejectors.set(
          volId,
          new Set(list.filter((s): s is string => typeof s === 'string'))
        )
    }
  }

  exportRejectors(): Array<[string, string[]]> {
    return [...this.rejectors].map(([k, v]) => [k, [...v]])
  }

  recordFailure(ws: CfWebSocket, now: number): number {
    const cutoff = now - FAILURE_WINDOW_MS
    const list = (this.failureTimes.get(ws) ?? []).filter((t) => t >= cutoff)
    list.push(now)
    this.failureTimes.set(ws, list)
    return list.length
  }

  pruneSalts(now: number) {
    for (const [salt, exp] of this.spentSalts)
      if (exp <= now) this.spentSalts.delete(salt)
    while (this.spentSalts.size > MAX_SPENT_SALTS) {
      const oldest = this.spentSalts.keys().next().value
      if (!oldest) break
      this.spentSalts.delete(oldest)
    }
  }

  prune(now: number) {
    this.pruneSalts(now)
    this.pruneQuarantined(now)
    for (const [leaseId, rec] of this.leaseReceipts)
      if (rec.expiresAt <= now) this.leaseReceipts.delete(leaseId)
  }
}

export function sweepExpiredPending(
  ctx: DurableObjectState,
  now: number,
  timeoutMs: number
) {
  for (const ws of ctx.getWebSockets()) {
    const att = readPoolAttachment(ws)
    if (att?.kind === 'pending' && now - att.connectedAt >= timeoutMs)
      safeClose(ws, 4001, 'Handshake timeout')
  }
}
