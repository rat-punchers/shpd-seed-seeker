import { randomBytes, randomInt } from 'node:crypto'
import { seedToCode } from '../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import {
  type LeaseReceipt,
  MAX_LEASE_RECEIPTS,
  MAX_PERSISTED_RECEIPTS,
  MAX_QUARANTINED,
  MAX_REJECTOR_HASHES,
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

export { seedToCode }

const CANARY_WINDOW_SEEDS = 64
export const MAX_SPENT_SALTS = 4_096
export const MAX_SPENT_SALTS_PER_IP = 64
export const MAX_REJECTOR_ENTRIES = 512
const FAILURE_WINDOW_MS = 30_000

/**
 * Verified SHPD v4.0.4 floor-1 canary cases.
 * Disguised on the wire with random 16-hex job IDs and randomized 64-seed
 * windows; `canary`, `expectedSeed`, and `expectedCode` stay strictly server-side.
 */
export const CANARY_CASES: readonly CanaryCase[] = [
  {
    queryJson: JSON.stringify({
      requirements: [
        { kind: 'weapon', item: 'throwing_spear', upgrade: { at_least: 2 } },
      ],
      max_depth: 1,
    }),
    expectedSeed: 0,
    expectedCode: seedToCode(0),
  },
  {
    queryJson: JSON.stringify({
      requirements: [{ kind: 'wand', item: 'wand_transfusion' }],
      max_depth: 1,
    }),
    expectedSeed: 209_956_136_344,
    expectedCode: seedToCode(209_956_136_344),
  },
  {
    queryJson: JSON.stringify({
      requirements: [{ kind: 'wand', item: 'wand_disintegration' }],
      max_depth: 1,
    }),
    expectedSeed: 217_811_744_263,
    expectedCode: seedToCode(217_811_744_263),
  },
  {
    queryJson: JSON.stringify({
      requirements: [
        { kind: 'weapon', item: 'fishing_spear', upgrade: { at_least: 1 } },
      ],
      max_depth: 1,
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
  private readonly saltOwners = new Map<string, string>()
  readonly quarantined = new Map<string, number>()
  readonly rejectors = new Map<string, Set<string>>()
  private readonly failureTimes = new WeakMap<CfWebSocket, number[]>()

  clear() {
    this.leaseReceipts.clear()
    this.spentSalts.clear()
    this.saltOwners.clear()
    this.quarantined.clear()
    this.rejectors.clear()
  }

  isSaltSpent(salt: string, now: number): boolean {
    const expiresAt = this.spentSalts.get(salt)
    if (expiresAt === undefined) return false
    if (expiresAt <= now) {
      this.spentSalts.delete(salt)
      this.saltOwners.delete(salt)
      return false
    }
    return true
  }

  consumeSalt(
    salt: string,
    expiresAt: number,
    now: number,
    clientHash?: string
  ) {
    if (expiresAt <= now || this.isSaltSpent(salt, now)) return false
    if (this.spentSalts.size >= MAX_SPENT_SALTS) this.pruneSalts(now)
    if (this.spentSalts.size >= MAX_SPENT_SALTS) return false
    if (clientHash) {
      let count = 0
      for (const [key, owner] of this.saltOwners) {
        if (owner !== clientHash || !this.isSaltSpent(key, now)) continue
        if (++count >= MAX_SPENT_SALTS_PER_IP) return false
      }
      this.saltOwners.set(salt, clientHash)
    }
    this.spentSalts.set(salt, expiresAt)
    return true
  }

  exportSpentSalts(now: number): Array<[string, number, string?]> {
    this.pruneSalts(now)
    return [...this.spentSalts].map(([salt, exp]) => {
      const owner = this.saltOwners.get(salt)
      return owner ? [salt, exp, owner] : [salt, exp]
    })
  }

  restoreSpentSalts(entries?: Array<[string, number, string?]>) {
    for (const entry of entries ?? []) {
      const [salt, exp, owner] = entry
      this.spentSalts.set(salt, exp)
      if (owner) this.saltOwners.set(salt, owner)
    }
  }

  recordReceipt(leaseId: number, receipt: LeaseReceipt) {
    this.leaseReceipts.set(leaseId, receipt)
    while (this.leaseReceipts.size > MAX_LEASE_RECEIPTS) {
      const oldest = this.leaseReceipts.keys().next().value
      if (oldest === undefined) break
      this.leaseReceipts.delete(oldest)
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
    if (set.size < MAX_REJECTOR_HASHES) set.add(rejectorKey)
    while (this.rejectors.size > MAX_REJECTOR_ENTRIES) {
      const oldest = this.rejectors.keys().next().value
      if (!oldest) break
      this.rejectors.delete(oldest)
    }
    return set.size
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
    for (const salt of this.spentSalts.keys()) this.isSaltSpent(salt, now)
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
    if (ws.readyState !== 1) continue
    const att = readPoolAttachment(ws)
    if (att?.kind === 'pending' && now - att.connectedAt >= timeoutMs)
      safeClose(ws, 4001, 'Handshake timeout')
  }
}
