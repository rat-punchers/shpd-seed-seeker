import { randomInt } from 'node:crypto'
import type { PoolJob, VolunteerAttachment } from './pool-state'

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
      e.endSeedExclusive - e.startSeed <= maxSeeds &&
      !sameParty(vol.id, vol.clientHash, e.volId, e.clientHash)
    )
      eligible.push(i)
  }
  if (!eligible.length) return undefined
  const idx = eligible[randomInt(eligible.length)] ?? eligible[0]
  if (idx === undefined) return undefined
  const [entry] = job.recentEmpty.splice(idx, 1)
  if (!entry) return undefined
  return {
    startSeed: entry.startSeed,
    endSeedExclusive: entry.endSeedExclusive,
    auditOf: {
      volId: entry.volId,
      contributor: entry.contributor,
      clientHash: entry.clientHash,
    },
  }
}
