import { randomInt } from 'node:crypto'
import { MAX_PUBLIC_RATE } from '../src/features/environments/community'
import {
  CANARY_JOB_ID,
  MAX_PACKET_MATCHES,
  MAX_POOL_PACKET_SEEDS,
  MIN_POOL_PACKET_SEEDS,
  type PoolStatusSnapshot,
} from '../src/features/environments/pool-protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import { pickCanaryLease } from './pool-canaries'
import { claimJobRange, selectFairJob } from './pool-io'
import * as ps from './pool-state'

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

export interface LeaseReport {
  jobId: string
  leaseId: number
  from: number
  to: number
  elapsedMs: number
  matches: ReadonlyArray<{ value: number; code: string }>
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

  hydrateJobs(stored: ps.StoredPoolJob[]) {
    this.jobs.clear()
    for (const row of stored) {
      this.jobs.set(row.jobId, {
        ...row,
        reissue: ps.sanitizeReissue(row.reissue),
        activeLeases: 0,
        rateRing: ps.createRateRing(),
        failedVolunteers: new Set(),
        excludedVolunteers: new Set(),
        rejectCount: row.rejectCount ?? 0,
        completedPackets: row.completedPackets ?? 0,
      })
    }
  }

  exportJobs(): ps.StoredPoolJob[] {
    const out: ps.StoredPoolJob[] = []
    for (const {
      reissue,
      activeLeases: _a,
      rateRing: _r,
      failedVolunteers: _f,
      excludedVolunteers: _e,
      ...rest
    } of this.jobs.values())
      out.push(
        reissue.length
          ? { ...rest, reissue: reissue.slice(0, ps.MAX_REISSUE_PERSIST) }
          : rest
      )
    return out
  }

  addJob(
    jobId: string,
    searcherId: string,
    queryJson: string,
    startSeed: number,
    probability: number | undefined,
    now: number,
    clientHash?: string
  ): ps.PoolJob | null {
    if (this.jobs.size >= ps.MAX_POOL_JOBS) return null
    let minComputeMs = Infinity
    for (const j of this.jobs.values())
      if (j.computeMs < minComputeMs) minComputeMs = j.computeMs
    const cursor =
      (Math.max(0, Math.floor(startSeed)) + Math.floor(TOTAL_SEEDS / 2)) %
      TOTAL_SEEDS
    const job: ps.PoolJob = {
      jobId,
      searcherId,
      ...(clientHash ? { clientHash } : {}),
      queryJson,
      probability,
      cursor,
      computeMs: Number.isFinite(minComputeMs) ? minComputeMs : 0,
      matchesFound: 0,
      tested: 0,
      createdAt: now,
      rejectCount: 0,
      completedPackets: 0,
      reissue: [],
      activeLeases: 0,
      rateRing: ps.createRateRing(),
      failedVolunteers: new Set(),
      excludedVolunteers: new Set(),
    }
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
    if (vol.quarantined || !this.jobs.size) return undefined
    const job = this.pickJob(totalVolunteers, vol.id)
    if (!job) return undefined
    const packetMs = ps.targetPacketMs(totalVolunteers)
    const needsCanary =
      vol.canariesPassed === 0 ||
      vol.forceCanary === true ||
      (vol.nextCanaryAt !== undefined
        ? vol.packetsDone >= vol.nextCanaryAt
        : vol.packetsDone >= 20 * vol.canariesPassed)
    if (needsCanary) {
      const picked = pickCanaryLease(this.nextLease++, now, packetMs)
      vol.lease = picked.lease
      return picked
    }
    const empirical = vol.packetsDone > 0 && vol.rate > 0
    const maxSeeds = empirical
      ? MAX_POOL_PACKET_SEEDS
      : INITIAL_MAX_PACKET_SEEDS
    const baseRate = empirical
      ? vol.rate
      : Math.max(250, Math.min(4, vol.cores) * 600)
    const size = Math.max(
      MIN_POOL_PACKET_SEEDS,
      Math.min(maxSeeds, Math.round((baseRate * packetMs) / 1000))
    )
    const { startSeed, endSeedExclusive } = claimJobRange(
      job,
      size,
      TOTAL_SEEDS
    )
    const lease: ps.PoolLease = {
      jobId: job.jobId,
      leaseId: this.nextLease++,
      startSeed,
      endSeedExclusive,
      issuedAt: now,
      expiresAt: now + Math.max(60_000, packetMs * 3),
    }
    vol.lease = lease
    job.activeLeases++
    return { lease, queryJson: job.queryJson }
  }

  completeLease(vol: ps.VolunteerAttachment, rep: LeaseReport, now: number) {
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
      const exactMatch =
        lease.expectedSeed !== undefined &&
        lease.expectedCode !== undefined &&
        rep.matches.length === 1 &&
        rep.matches[0]?.value === lease.expectedSeed &&
        rep.matches[0]?.code === lease.expectedCode
      if (!exactMatch) {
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
    if (
      rep.to < lease.endSeedExclusive &&
      (tested < MIN_POOL_PACKET_SEEDS ||
        (!cappedPartial && wallMs < MIN_PARTIAL_ELAPSED_MS))
    ) {
      pushReissue(job, lease.startSeed, lease.endSeedExclusive)
      return { ok: false, subMinPartial: true, tested: 0 }
    }
    const wallRate = Math.round((tested * 1000) / wallMs)
    if (wallRate > ps.MAX_VOLUNTEER_RATE) {
      vol.quarantined = true
      pushReissue(job, lease.startSeed, lease.endSeedExclusive)
      return { ok: false, quarantine: true, tested: 0 }
    }
    const computeDelta = Math.min(wallMs, MAX_COMPUTE_PER_PACKET_MS)
    vol.consecutiveTimeouts = 0
    vol.rate =
      vol.rate > 0 ? Math.round(vol.rate * 0.6 + wallRate * 0.4) : wallRate
    vol.packetsDone++
    job.computeMs += computeDelta
    job.tested += tested
    job.completedPackets++
    job.matchesFound += rep.matches.length
    ps.recordJobTested(job, now, tested)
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
    if (excludeVolId) job.excludedVolunteers.add(excludeVolId)
    pushReissue(job, start, end)
  }

  recordJobFailure(jobId: string, volId: string, clientHash?: string) {
    const job = this.jobs.get(jobId)
    if (!job) return { job: undefined, evict: false }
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
    job.activeLeases = Math.max(0, job.activeLeases - 1)
    pushReissue(job, lease.startSeed, lease.endSeedExclusive)
  }

  status(
    volunteers: ps.VolunteerAttachment[],
    now: number
  ): PoolStatusSnapshot {
    let activeHelpers = 0
    for (const v of volunteers) if (v.lease && !v.quarantined) activeHelpers++
    let rate = 0
    for (const job of this.jobs.values()) rate += ps.jobRate(job, now)
    return {
      volunteers: volunteers.filter((v) => !v.quarantined).length,
      activeHelpers,
      searches: this.jobs.size,
      rate: Math.min(MAX_PUBLIC_RATE, rate),
      packetMs: ps.targetPacketMs(volunteers.length),
    }
  }
}
