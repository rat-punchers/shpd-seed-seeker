import { randomInt } from 'node:crypto'
import {
  CANARY_JOB_ID,
  MAX_PACKET_MATCHES,
  MIN_POOL_PACKET_SEEDS,
  type PoolStatusSnapshot,
} from '../src/features/environments/pool-protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import { pickCanaryLease } from './pool-canaries'
import {
  buildPoolStatus,
  claimJobRange,
  computePacketSize,
  createPoolJob,
  selectFairJob,
} from './pool-io'
import {
  finishSpotCheck,
  pickEmptyAudit,
  pickSpotCheckLease,
  recordEmptyLease,
  recordSpotCheckSeeds,
  releaseSpotCheck,
} from './pool-spotcheck'
import * as ps from './pool-state'
import { exportPoolJobs, hydratePoolJobs } from './pool-storage'
import { uint } from './pool-validation'

export type { LeaseReport } from './pool-state'
export { CANARY_JOB_ID }
export const { MAX_POOL_JOBS, targetPacketMs } = ps
export const INITIAL_MAX_PACKET_SEEDS = 16_384

const MIN_PARTIAL_ELAPSED_MS = 500
const MAX_COMPUTE_PER_PACKET_MS = 60_000

function pushReissue(
  job: ps.PoolJob,
  startSeed: number,
  endSeedExclusive: number
) {
  if (job.reissue.length < ps.MAX_REISSUE_MEMORY)
    job.reissue.push({ startSeed, endSeedExclusive })
}

/** Multi-tenant fair scheduler with exact disguised canaries & wall-clock guards. */
export class PoolScheduler {
  readonly jobs = new Map<string, ps.PoolJob>()
  private nextLease = 1

  getNextLease = () => this.nextLease
  removeJob = (jobId: string) => this.jobs.delete(jobId)

  seedNextLease(next: number) {
    if (Number.isSafeInteger(next) && next > this.nextLease)
      this.nextLease = next
  }

  hydrateJobs = (stored: ps.StoredPoolJob[]) =>
    hydratePoolJobs(this.jobs, stored)

  exportJobs = (): ps.StoredPoolJob[] => exportPoolJobs(this.jobs.values())

  addJob(
    jobId: string,
    searcherId: string,
    queryJson: string,
    startSeed: number,
    probability: number | undefined,
    now: number,
    clientHash?: string
  ): ps.PoolJob | null {
    if (this.jobs.size >= ps.MAX_POOL_JOBS || this.jobs.has(jobId)) return null
    if (!uint(startSeed, TOTAL_SEEDS - 1)) return null
    const job = createPoolJob(
      this.jobs.values(),
      jobId,
      searcherId,
      queryJson,
      startSeed,
      probability,
      now,
      TOTAL_SEEDS,
      clientHash
    )
    this.jobs.set(jobId, job)
    return job
  }

  pickJob = (volunteers: number, excludeVolId?: string) =>
    selectFairJob(this.jobs.values(), volunteers, excludeVolId)

  issueLease(
    vol: ps.VolunteerAttachment,
    totalVolunteers: number,
    now: number
  ): { lease: ps.PoolLease; queryJson: string } | undefined {
    if (vol.lease || vol.quarantined || !this.jobs.size) return undefined
    const job = this.pickJob(totalVolunteers, vol.id)
    if (!job) return undefined
    const packetMs = ps.targetPacketMs(totalVolunteers)
    const { maxSeeds, size } = computePacketSize(
      vol,
      packetMs,
      INITIAL_MAX_PACKET_SEEDS
    )
    const regularCheck =
      vol.canariesPassed === 0 ||
      vol.forceCanary === true ||
      vol.packetsDone >= (vol.nextCanaryAt ?? 20 * vol.canariesPassed)
    const hasDispute = [...this.jobs.values()].some((j) =>
      j.spotChecks.some((s) => Boolean(s.dispute))
    )
    if (regularCheck || hasDispute) {
      const spot = pickSpotCheckLease(
        this.jobs.values(),
        vol,
        this.nextLease,
        size,
        TOTAL_SEEDS,
        now,
        packetMs,
        !regularCheck
      )
      if (spot) {
        this.nextLease++
        vol.lease = spot.lease
        spot.job.activeLeases++
        return { lease: spot.lease, queryJson: spot.queryJson }
      }
      if (regularCheck) {
        const picked = pickCanaryLease(this.nextLease++, now, packetMs)
        vol.lease = picked.lease
        return picked
      }
    }
    const audited = pickEmptyAudit(job, vol, maxSeeds)
    const range = audited ?? claimJobRange(job, size, TOTAL_SEEDS)
    const lease: ps.PoolLease = {
      jobId: job.jobId,
      leaseId: this.nextLease++,
      startSeed: range.startSeed,
      endSeedExclusive: range.endSeedExclusive,
      issuedAt: now,
      expiresAt: now + Math.max(60_000, packetMs * 3),
      ...(audited ? { auditOf: audited.auditOf } : {}),
    }
    vol.lease = lease
    job.activeLeases++
    return { lease, queryJson: job.queryJson }
  }

  completeLease(
    vol: ps.VolunteerAttachment,
    rep: ps.LeaseReport,
    now: number
  ): ps.LeaseOutcome {
    const lease = vol.lease
    if (
      !lease ||
      lease.leaseId !== rep.leaseId ||
      lease.jobId !== rep.jobId ||
      rep.from !== lease.startSeed ||
      rep.to <= rep.from ||
      rep.to > lease.endSeedExclusive
    )
      return { ok: false, tested: 0 }
    vol.lease = undefined
    const tested = rep.to - rep.from
    const wallMs = Math.max(1, now - lease.issuedAt)
    if (lease.canary) {
      const ok =
        lease.expectedSeed !== undefined &&
        rep.matches.length === 1 &&
        rep.matches[0]?.value === lease.expectedSeed &&
        rep.matches[0]?.code === lease.expectedCode
      if (!ok) {
        vol.quarantined = true
        return { ok: false, canary: true, quarantine: true, tested: 0 }
      }
      vol.canariesPassed++
      vol.forceCanary = false
      vol.nextCanaryAt = vol.packetsDone + randomInt(8, 26)
      vol.consecutiveTimeouts = 0
      return { ok: true, canary: true, tested }
    }
    const job = this.jobs.get(rep.jobId)
    if (!job) return { ok: true, tested: 0 }
    job.activeLeases = Math.max(0, job.activeLeases - 1)
    const cappedPartial = rep.matches.length >= MAX_PACKET_MATCHES
    const isSynthetic = Boolean(lease.spotCheck || lease.auditOf)
    if (
      rep.to < lease.endSeedExclusive &&
      (tested < MIN_POOL_PACKET_SEEDS ||
        (!cappedPartial && wallMs < MIN_PARTIAL_ELAPSED_MS))
    ) {
      releaseSpotCheck(job, lease)
      if (!isSynthetic)
        pushReissue(job, lease.startSeed, lease.endSeedExclusive)
      return { ok: false, subMinPartial: true, tested: 0 }
    }
    const wallRate = Math.round((tested * 1000) / wallMs)
    if (wallRate > ps.MAX_VOLUNTEER_RATE) {
      vol.quarantined = true
      releaseSpotCheck(job, lease)
      if (!isSynthetic)
        pushReissue(job, lease.startSeed, lease.endSeedExclusive)
      return { ok: false, quarantine: true, tested: 0 }
    }
    const computeDelta = Math.min(wallMs, MAX_COMPUTE_PER_PACKET_MS)
    vol.consecutiveTimeouts = 0
    vol.rate =
      vol.rate > 0 ? Math.round(vol.rate * 0.6 + wallRate * 0.4) : wallRate
    vol.packetsDone++
    if (lease.spotCheck)
      return finishSpotCheck(
        job,
        vol,
        lease.spotCheck,
        rep,
        tested,
        computeDelta
      )
    if (lease.auditOf) {
      if (rep.matches.length > 0) {
        job.matchesFound += rep.matches.length
        const a = lease.auditOf
        recordSpotCheckSeeds(job, rep.leaseId, vol, rep.matches, {
          accusedVolId: a.volId,
          accusedContributor: a.contributor,
          accusedClientHash: a.clientHash,
        })
      }
      return { ok: true, audit: true, tested, computeMs: computeDelta, job }
    }
    job.computeMs += computeDelta
    job.actualComputeMs += computeDelta
    job.tested += tested
    job.completedPackets++
    job.matchesFound += rep.matches.length
    ps.recordJobTested(job, now, tested)
    if (rep.matches.length > 0)
      recordSpotCheckSeeds(job, rep.leaseId, vol, rep.matches)
    else if (rep.to === lease.endSeedExclusive)
      recordEmptyLease(job, lease.startSeed, lease.endSeedExclusive, vol)
    if (rep.to < lease.endSeedExclusive)
      pushReissue(job, rep.to, lease.endSeedExclusive)
    return { ok: true, tested, computeMs: computeDelta, job }
  }

  requeueRange(
    jobId: string,
    start: number,
    end: number,
    matches: number,
    tested = 0,
    computeMs = 0,
    excludeVolId?: string
  ) {
    const job = this.jobs.get(jobId)
    if (!job) return
    job.matchesFound = Math.max(0, job.matchesFound - matches)
    job.tested = Math.max(0, job.tested - tested)
    job.computeMs = Math.max(0, job.computeMs - computeMs)
    job.actualComputeMs = Math.max(0, job.actualComputeMs - computeMs)
    if (excludeVolId) job.excludedVolunteers.add(excludeVolId)
    pushReissue(job, start, end)
  }

  recordJobFailure(jobId: string, volId: string, clientHash?: string) {
    const job = this.jobs.get(jobId)
    if (!job) return { job: undefined, evict: false }
    if (job.excludedVolunteers.size < ps.MAX_VOLUNTEERS)
      job.excludedVolunteers.add(volId)
    if (job.tested > 0 || job.completedPackets > 0) return { job, evict: false }
    job.failedVolunteers.add(clientHash ? `ip:${clientHash}` : volId)
    return {
      job,
      evict: job.failedVolunteers.size >= ps.MAX_JOB_FAILED_VOLUNTEERS,
    }
  }

  releaseLease(vol: ps.VolunteerAttachment) {
    const lease = vol.lease
    if (!lease) return
    vol.lease = undefined
    const job = lease.canary ? undefined : this.jobs.get(lease.jobId)
    if (!job) return
    releaseSpotCheck(job, lease)
    job.activeLeases = Math.max(0, job.activeLeases - 1)
    if (!lease.spotCheck && !lease.auditOf)
      pushReissue(job, lease.startSeed, lease.endSeedExclusive)
  }

  status = (
    volunteers: ps.VolunteerAttachment[],
    now: number
  ): PoolStatusSnapshot => buildPoolStatus(this.jobs.values(), volunteers, now)
}
