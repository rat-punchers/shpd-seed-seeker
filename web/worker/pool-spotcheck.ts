import { randomInt } from 'node:crypto'
import { MAX_PACKET_MATCHES } from '../src/features/environments/pool-protocol'
import { sameParty } from './pool-audits'

export {
  type EmptyLeaseRecord,
  type LeaseAudit,
  pickEmptyAudit,
  recordEmptyLease,
  sanitizeEmptyLeases,
} from './pool-audits'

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
  confirmerContributor?: string
  activeLeaseId?: number
  dispute?: SpotCheckDispute
}

export const MAX_JOB_SPOT_CHECKS = 12
export const MIN_SPOT_CHECK_SPAN = 4_096
export function verifierKey(
  volId: string,
  clientHash: string | undefined
): string {
  return clientHash ? `ip:${clientHash}` : `v:${volId}`
}

export function releaseSpotCheck(job: PoolJob, lease: PoolLease) {
  if (!lease.spotCheck) return
  const spot = job.spotChecks.find((s) => s.activeLeaseId === lease.leaseId)
  if (spot) spot.activeLeaseId = undefined
}

export function recordSpotCheckSeeds(
  job: PoolJob,
  leaseId: number,
  vol: VolunteerAttachment,
  matches: ReadonlyArray<{ value: number; code: string }>,
  dispute?: SpotCheckDispute
) {
  if (!matches.length) return
  for (const m of matches) {
    // Only the assigned verifier can settle a spot. Overlapping reports
    // (including repeats from the source) never count as verification.
    if (job.spotChecks.some((s) => s.seed === m.value)) continue
    if (job.spotChecks.length >= MAX_JOB_SPOT_CHECKS) {
      const index = job.spotChecks.findIndex(
        (s) => !s.dispute && !s.activeLeaseId
      )
      if (index < 0) continue
      job.spotChecks.splice(index, 1)
    }
    job.spotChecks.push({
      seed: m.value,
      code: m.code,
      sourceLeaseId: leaseId,
      sourceVolId: vol.id,
      sourceContributor: vol.contributor,
      sourceClientHash: vol.clientHash,
      confirmers: [],
      ...(dispute ? { dispute } : {}),
    })
  }
}

export function purgeLeaseSpotChecks(job: PoolJob, leaseId: number) {
  if (!job.spotChecks.length) return
  job.spotChecks = job.spotChecks.filter((s) => s.sourceLeaseId !== leaseId)
}

function spotEligibleFor(
  spot: SpotCheckSeed,
  vol: VolunteerAttachment
): boolean {
  if (
    spot.activeLeaseId !== undefined ||
    (vol.contributor &&
      (vol.contributor === spot.sourceContributor ||
        vol.contributor === spot.dispute?.accusedContributor ||
        vol.contributor === spot.confirmerContributor)) ||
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
  // Floor spot-check span so rate-throttling cannot shrink it to 256 seeds
  // and brute-force every seed in the range.
  const span = Math.min(totalSeeds, Math.max(size, MIN_SPOT_CHECK_SPAN))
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
  spot.activeLeaseId = leaseId
  return { job, lease, queryJson: job.queryJson }
}

/** Resolve ordinary matches once. A disputed omission needs two independent confirmations. */
export function finishSpotCheck(
  job: PoolJob,
  vol: VolunteerAttachment,
  spotCheck: { expectedSeed: number; expectedCode: string },
  rep: {
    leaseId: number
    from: number
    to: number
    matches: ReadonlyArray<{ value: number; code: string }>
  },
  tested: number,
  computeMs: number
): LeaseOutcome {
  const { expectedSeed, expectedCode } = spotCheck
  // The source may have been purged and the same seed reported again.
  // Only the exact reservation may settle a dispute or suppress a match.
  const spotIdx = job.spotChecks.findIndex(
    (s) => s.seed === expectedSeed && s.activeLeaseId === rep.leaseId
  )
  const spot = spotIdx >= 0 ? job.spotChecks[spotIdx] : undefined
  const base = {
    ok: true,
    spotCheck: true,
    expectedSeed,
    tested,
    computeMs,
    job,
  }
  if (spot) spot.activeLeaseId = undefined
  if (!spot || spot.code !== expectedCode || !spotEligibleFor(spot, vol))
    return { ...base, expectedSeed: undefined }
  if (expectedSeed < rep.from || expectedSeed >= rep.to) {
    vol.forceCanary = true
    return base
  }
  // A capped report proves nothing: a cheat can claim every seed, and an honest
  // volunteer hits the cap on a dense query. Neither pass nor punish it.
  const span = rep.to - rep.from
  if (
    rep.matches.length >= 64 &&
    rep.matches.length >= Math.min(MAX_PACKET_MATCHES, span)
  ) {
    vol.forceCanary = true
    return { ...base, creditBlocked: true }
  }
  const found = rep.matches.some(
    (m) => m.value === expectedSeed && m.code === expectedCode
  )
  if (found) {
    vol.canariesPassed++
    vol.forceCanary = false
    vol.nextCanaryAt = vol.packetsDone + randomInt(8, 26)
    if (spot.dispute && !spot.confirmers.length) {
      spot.confirmers.push(verifierKey(vol.id, vol.clientHash))
      spot.confirmerContributor = vol.contributor
      return base
    }
    job.spotChecks.splice(spotIdx, 1)
    return { ...base, quarantineAccused: spot.dispute }
  }
  if (spot.dispute) {
    job.spotChecks.splice(spotIdx, 1)
    // Split independent verdicts cannot justify quarantining either party.
    if (spot.confirmers.length) {
      vol.forceCanary = true
      return { ...base, creditBlocked: true }
    }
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
