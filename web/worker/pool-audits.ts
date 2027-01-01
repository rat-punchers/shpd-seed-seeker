import { randomInt } from 'node:crypto'
import { validPeerId } from '../src/features/environments/protocol'
import type { PoolJob, VolunteerAttachment } from './pool-state'
import { optionalHash, uint } from './pool-validation'

export interface EmptyLeaseRecord {
  startSeed: number
  endSeedExclusive: number
  volId: string
  contributor?: string
  clientHash?: string
}

export interface LeaseAudit {
  volId: string
  contributor?: string
  clientHash?: string
}

const MAX_RECENT_EMPTY = 16
const AUDIT_SAMPLE_DENOM = 12

export function sameParty(
  volId: string,
  clientHash: string | undefined,
  otherVolId: string,
  otherClientHash: string | undefined
): boolean {
  if (volId === otherVolId) return true
  return Boolean(
    clientHash && otherClientHash && clientHash === otherClientHash
  )
}

export function recordEmptyLease(
  job: PoolJob,
  startSeed: number,
  endSeedExclusive: number,
  vol: VolunteerAttachment
) {
  job.recentEmpty.push({
    startSeed,
    endSeedExclusive,
    volId: vol.id,
    contributor: vol.contributor,
    clientHash: vol.clientHash,
  })
  while (job.recentEmpty.length > MAX_RECENT_EMPTY) job.recentEmpty.shift()
}

/** Probabilistically select a recent zero-match range from another party to audit. */
export function pickEmptyAudit(
  job: PoolJob,
  vol: VolunteerAttachment,
  maxSeeds: number,
  forceSample = false
):
  | { startSeed: number; endSeedExclusive: number; auditOf: LeaseAudit }
  | undefined {
  if (!job.recentEmpty.length) return undefined
  if (!forceSample && randomInt(AUDIT_SAMPLE_DENOM) !== 0) return undefined
  const eligible: number[] = []
  for (let i = 0; i < job.recentEmpty.length; i++) {
    const e = job.recentEmpty[i]
    if (
      e &&
      e.endSeedExclusive > e.startSeed &&
      !sameParty(vol.id, vol.clientHash, e.volId, e.clientHash)
    )
      eligible.push(i)
  }
  if (!eligible.length) return undefined
  const idx = eligible[randomInt(eligible.length)] ?? eligible[0]
  if (idx === undefined) return undefined
  const [entry] = job.recentEmpty.splice(idx, 1)
  if (!entry) return undefined
  const len = entry.endSeedExclusive - entry.startSeed
  // Audit a random subrange when the recorded empty lease exceeds this
  // volunteer's max packet size, preventing high-rate leases from dodging audits.
  const slice = Math.min(len, Math.max(1, maxSeeds))
  const offset = len > slice ? randomInt(len - slice + 1) : 0
  return {
    startSeed: entry.startSeed + offset,
    endSeedExclusive: entry.startSeed + offset + slice,
    auditOf: {
      volId: entry.volId,
      contributor: entry.contributor,
      clientHash: entry.clientHash,
    },
  }
}

export function sanitizeEmptyLeases(
  raw: unknown,
  totalSeeds: number
): EmptyLeaseRecord[] {
  if (!Array.isArray(raw)) return []
  const out: EmptyLeaseRecord[] = []
  for (const r of raw.slice(-MAX_RECENT_EMPTY)) {
    if (!r || typeof r !== 'object' || Array.isArray(r)) continue
    const e = r as EmptyLeaseRecord
    if (
      !uint(e.startSeed, totalSeeds - 1) ||
      !uint(e.endSeedExclusive, totalSeeds) ||
      e.endSeedExclusive <= e.startSeed ||
      !validPeerId(e.volId) ||
      !optionalHash(e.contributor) ||
      !optionalHash(e.clientHash)
    )
      continue
    out.push({
      startSeed: e.startSeed,
      endSeedExclusive: e.endSeedExclusive,
      volId: e.volId,
      ...(e.contributor ? { contributor: e.contributor } : {}),
      ...(e.clientHash ? { clientHash: e.clientHash } : {}),
    })
  }
  return out
}
