import { randomInt } from 'node:crypto'
import type {
  LeaseOutcome,
  PoolJob,
  PoolLease,
  VolunteerAttachment,
} from './pool-state'

export interface SpotCheckDispute {
  accusedVolId: string
  accusedContributor?: string
  accusedClientHash?: string
}

export interface SpotCheckSeed {
  seed: number
  code: string
  sourceLeaseId: number
  sourceVolId: string
  sourceContributor?: string
  sourceClientHash?: string
  confirmers: string[]
  dispute?: SpotCheckDispute
}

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

const MAX_JOB_SPOT_CHECKS = 12
const MAX_RECENT_EMPTY = 16
const AUDIT_SAMPLE_DENOM = 12

export function verifierKey(
  volId: string,
  clientHash: string | undefined
): string {
  return clientHash ? `ip:${clientHash}` : `v:${volId}`
}

function sameParty(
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

export function recordSpotCheckSeeds(
  job: PoolJob,
  leaseId: number,
  vol: VolunteerAttachment,
  matches: ReadonlyArray<{ value: number; code: string }>,
  dispute?: SpotCheckDispute
) {
  if (!matches.length) return
  const key = verifierKey(vol.id, vol.clientHash)
  for (const m of matches) {
    const existing = job.spotChecks.find((s) => s.seed === m.value)
    if (existing) {
      if (!existing.confirmers.includes(key)) existing.confirmers.push(key)
      continue
    }
    job.spotChecks.push({
      seed: m.value,
      code: m.code,
      sourceLeaseId: leaseId,
      sourceVolId: vol.id,
      sourceContributor: vol.contributor,
      sourceClientHash: vol.clientHash,
      confirmers: [key],
      ...(dispute ? { dispute } : {}),
    })
    while (job.spotChecks.length > MAX_JOB_SPOT_CHECKS) job.spotChecks.shift()
  }
}

export function purgeLeaseSpotChecks(job: PoolJob, leaseId: number) {
  if (!job.spotChecks.length) return
  job.spotChecks = job.spotChecks.filter((s) => s.sourceLeaseId !== leaseId)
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

function spotEligibleFor(
  spot: SpotCheckSeed,
  vol: VolunteerAttachment
): boolean {
  if (
    sameParty(vol.id, vol.clientHash, spot.sourceVolId, spot.sourceClientHash)
  )
    return false
  const key = verifierKey(vol.id, vol.clientHash)
  if (spot.confirmers.includes(key)) return false
  if (
    spot.dispute &&
    sameParty(
      vol.id,
      vol.clientHash,
      spot.dispute.accusedVolId,
      spot.dispute.accusedClientHash
    )
  )
    return false
  return true
}

/** Pick an indistinguishable normal-sized real-job spot-check, prioritizing disputes. */
export function pickSpotCheckLease(
  jobs: Iterable<PoolJob>,
  vol: VolunteerAttachment,
  leaseId: number,
  size: number,
  totalSeeds: number,
  now: number,
  packetMs: number,
  disputesOnly = false
): { job: PoolJob; lease: PoolLease; queryJson: string } | undefined {
  let candidate: { job: PoolJob; spot: SpotCheckSeed } | undefined
  for (const job of jobs) {
    if (
      job.failedVolunteers.has(vol.id) ||
      job.excludedVolunteers.has(vol.id) ||
      !job.spotChecks.length
    )
      continue
    const disputed = job.spotChecks.find(
      (s) => s.dispute && spotEligibleFor(s, vol)
    )
    if (disputed) {
      candidate = { job, spot: disputed }
      break
    }
    if (!disputesOnly && !candidate) {
      const eligible = job.spotChecks.filter((s) => spotEligibleFor(s, vol))
      const picked = eligible.length
        ? eligible[randomInt(eligible.length)]
        : undefined
      if (picked) candidate = { job, spot: picked }
    }
  }
  if (!candidate) return undefined
  const { job, spot } = candidate
  const span = Math.min(size, totalSeeds)
  const offset = randomInt(span)
  const maxStart = Math.max(0, totalSeeds - span)
  const startSeed = Math.max(0, Math.min(maxStart, spot.seed - offset))
  const lease: PoolLease = {
    jobId: job.jobId,
    leaseId,
    startSeed,
    endSeedExclusive: startSeed + span,
    issuedAt: now,
    expiresAt: now + Math.max(60_000, packetMs * 3),
    spotCheck: { expectedSeed: spot.seed, expectedCode: spot.code },
  }
  return { job, lease, queryJson: job.queryJson }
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

/** Evaluate a real-job spot-check using 2-of-3 tie-breaking to prevent framing. */
export function finishSpotCheck(
  job: PoolJob,
  vol: VolunteerAttachment,
  spotCheck: { expectedSeed: number; expectedCode: string },
  rep: {
    from: number
    to: number
    matches: ReadonlyArray<{ value: number; code: string }>
  },
  tested: number,
  computeMs: number
): LeaseOutcome {
  const { expectedSeed, expectedCode } = spotCheck
  const spotIdx = job.spotChecks.findIndex((s) => s.seed === expectedSeed)
  const spot = spotIdx >= 0 ? job.spotChecks[spotIdx] : undefined
  const base = {
    ok: true,
    spotCheck: true,
    expectedSeed,
    tested,
    computeMs,
    job,
  }
  if (!spot) return base
  if (expectedSeed < rep.from || expectedSeed >= rep.to) {
    vol.forceCanary = true
    return base
  }
  const found = rep.matches.some(
    (m) => m.value === expectedSeed && m.code === expectedCode
  )
  if (found) {
    const key = verifierKey(vol.id, vol.clientHash)
    if (!spot.confirmers.includes(key)) spot.confirmers.push(key)
    const quarantineAccused = spot.dispute
    spot.dispute = undefined
    vol.canariesPassed++
    vol.forceCanary = false
    vol.nextCanaryAt = vol.packetsDone + randomInt(8, 26)
    return { ...base, ...(quarantineAccused ? { quarantineAccused } : {}) }
  }
  if (spot.confirmers.length >= 2) {
    vol.quarantined = true
    return { ok: false, spotCheck: true, quarantine: true, tested: 0 }
  }
  if (spot.dispute) {
    job.spotChecks.splice(spotIdx, 1)
    vol.canariesPassed++
    vol.forceCanary = false
    vol.nextCanaryAt = vol.packetsDone + randomInt(8, 26)
    return {
      ...base,
      quarantineAccused: {
        accusedVolId: spot.sourceVolId,
        accusedContributor: spot.sourceContributor,
        accusedClientHash: spot.sourceClientHash,
      },
    }
  }
  spot.dispute = {
    accusedVolId: vol.id,
    accusedContributor: vol.contributor,
    accusedClientHash: vol.clientHash,
  }
  vol.forceCanary = true
  return { ...base, creditBlocked: true }
}
