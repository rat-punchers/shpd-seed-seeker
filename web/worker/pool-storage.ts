import { isDeepStrictEqual } from 'node:util'
import {
  canonicalizePoolQuery,
  isValidPoolProbability,
} from '../src/features/environments/pool-protocol'
import { validPeerId } from '../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import type { PoolGuards } from './pool-canaries'
import type { PoolCheckpoint } from './pool-checkpoint'
import { readPoolMeta } from './pool-meta'
import type { PoolScheduler } from './pool-scheduler'
import {
  createRateRing,
  JOBS_KEY,
  jobStorageKey,
  type LegacyStoredPoolState,
  MAX_POOL_JOBS,
  MAX_REJECTS_PER_JOB,
  MAX_VOLUNTEERS,
  META_KEY,
  type PoolJob,
  readPoolAttachment,
  type SearcherAttachment,
  type StoredPoolJob,
  type StoredPoolMeta,
  sanitizeReissue,
  sendPoolJson,
  type VolunteerAttachment,
} from './pool-state'
import { optionalHash, uint } from './pool-validation'
import {
  type CfWebSocket,
  type DurableObjectState,
  type DurableObjectStorage,
  safeClose,
  safeSerializeAttachment,
} from './types'

export { PoolCheckpoint, savePoolStorage } from './pool-checkpoint'
export { buildStoredMeta } from './pool-meta'

function storedJob(row: StoredPoolJob): StoredPoolJob {
  const {
    jobId,
    searcherId,
    clientHash,
    queryJson,
    probability,
    cursor,
    computeMs,
    actualComputeMs,
    matchesFound,
    tested,
    createdAt,
    rejectCount,
    completedPackets,
  } = row
  const reissue = sanitizeReissue(row.reissue)
  return {
    jobId,
    searcherId,
    clientHash,
    queryJson,
    probability,
    cursor,
    computeMs,
    actualComputeMs,
    matchesFound,
    tested,
    createdAt,
    rejectCount,
    completedPackets,
    ...(reissue.length ? { reissue } : {}),
  }
}

export function hydratePoolJobs(
  jobs: Map<string, PoolJob>,
  stored: StoredPoolJob[]
) {
  jobs.clear()
  if (!Array.isArray(stored)) return
  for (const row of stored.slice(0, MAX_POOL_JOBS)) {
    if (
      !row ||
      Array.isArray(row) ||
      !validPeerId(row.jobId) ||
      !validPeerId(row.searcherId) ||
      !optionalHash(row.clientHash) ||
      !uint(row.cursor, TOTAL_SEEDS - 1) ||
      !uint(row.createdAt, Date.now()) ||
      !uint(row.computeMs) ||
      !uint(row.matchesFound) ||
      !uint(row.tested) ||
      (row.actualComputeMs !== undefined && !uint(row.actualComputeMs)) ||
      (row.rejectCount !== undefined &&
        !uint(row.rejectCount, MAX_REJECTS_PER_JOB)) ||
      (row.completedPackets !== undefined && !uint(row.completedPackets)) ||
      (row.probability !== undefined &&
        !isValidPoolProbability(row.probability))
    )
      continue
    const query = canonicalizePoolQuery(row.queryJson)
    if (!query.ok) continue
    const clean = storedJob(row)
    jobs.set(row.jobId, {
      ...clean,
      queryJson: query.queryJson,
      actualComputeMs: row.actualComputeMs ?? 0,
      reissue: clean.reissue ?? [],
      activeLeases: 0,
      rateRing: createRateRing(),
      failedVolunteers: new Set(),
      excludedVolunteers: new Set(),
      spotChecks: [],
      recentEmpty: [],
      matchSamples: [],
      rejectCount: row.rejectCount ?? 0,
      completedPackets: row.completedPackets ?? 0,
    })
  }
}

export function exportPoolJobs(jobs: Iterable<PoolJob>): StoredPoolJob[] {
  return Array.from(jobs, storedJob)
}

interface LoadedPoolStorage {
  meta: StoredPoolMeta
  original?: StoredPoolMeta
  jobs: StoredPoolJob[]
  migrated: boolean
}

export async function loadPoolStorage(
  storage: DurableObjectStorage
): Promise<LoadedPoolStorage> {
  const original = await storage.get<StoredPoolMeta>(META_KEY)
  if (original !== undefined) {
    const meta = readPoolMeta(original ?? {}, Date.now())
    const rows = await Promise.all(
      meta.jobIds.map((id) => storage.get<StoredPoolJob>(jobStorageKey(id)))
    )
    const jobs = rows.filter(
      (row, i): row is StoredPoolJob => !!row && row.jobId === meta.jobIds[i]
    )
    return { meta, original, jobs, migrated: false }
  }
  const legacy = await storage.get<StoredPoolJob[] | LegacyStoredPoolState>(
    JOBS_KEY
  )
  const state = Array.isArray(legacy) ? { jobs: legacy } : legacy
  const jobs = Array.isArray(state?.jobs)
    ? state.jobs.slice(0, MAX_POOL_JOBS)
    : []
  const meta = readPoolMeta(
    {
      nextLease: state?.nextLease,
      jobIds: jobs.map((j) => j?.jobId),
      credits: state?.credits,
      spentSalts: state?.spentSalts,
    },
    Date.now()
  )
  return { meta, jobs, migrated: legacy !== undefined }
}

interface HydrateTarget {
  ctx: DurableObjectState
  scheduler: PoolScheduler
  guards: PoolGuards
  volunteers: Map<CfWebSocket, VolunteerAttachment>
  searchers: Map<CfWebSocket, SearcherAttachment>
  searcherById: Map<string, CfWebSocket>
  credits: Map<string, number>
  checkpoint: PoolCheckpoint
}

export function hydratePoolSockets(
  target: HydrateTarget,
  loaded: LoadedPoolStorage,
  now: number
) {
  const { meta, jobs, original } = loaded
  const { scheduler, checkpoint, guards } = target
  checkpoint.meta = original
  if (original) {
    for (const id of meta.jobIds) checkpoint.jobs.set(id, undefined)
    for (const row of jobs) checkpoint.jobs.set(row.jobId, row)
  }
  scheduler.hydrateJobs(jobs)
  for (const [id, n] of meta.credits ?? []) target.credits.set(id, n)
  for (const [salt, exp] of meta.spentSalts ?? [])
    guards.spentSalts.set(salt, exp)
  for (const [id, rec] of meta.receipts ?? []) guards.recordReceipt(id, rec)
  for (const [key, exp] of meta.quarantined ?? [])
    guards.quarantined.set(key, exp)
  for (const [id, list] of meta.rejectors ?? [])
    guards.rejectors.set(id, new Set(list))

  const vols: Array<[CfWebSocket, VolunteerAttachment]> = []
  const ids = new Set<string>()
  const leases = new Set<number>()
  for (const ws of target.ctx.getWebSockets()) {
    if (ws.readyState !== 1) continue
    const att = readPoolAttachment(ws)
    if (!att || ids.has(att.id)) {
      safeClose(ws, 4003, 'Session expired')
      continue
    }
    ids.add(att.id)
    if (att.kind === 'searcher') {
      const job = att.jobId && scheduler.jobs.get(att.jobId)
      if (
        !job ||
        job.searcherId !== att.id ||
        job.clientHash !== att.clientHash
      ) {
        safeClose(ws, 4003, 'Search expired')
        continue
      }
      target.searchers.set(ws, att)
      target.searcherById.set(att.id, ws)
    } else if (att.kind === 'volunteer') {
      if (
        vols.length >= MAX_VOLUNTEERS ||
        (att.lease && leases.has(att.lease.leaseId))
      ) {
        safeClose(ws, 4003, 'Session expired')
        continue
      }
      if (att.lease) leases.add(att.lease.leaseId)
      vols.push([ws, att])
    }
  }

  for (const job of scheduler.jobs.values()) {
    const ws = target.searcherById.get(job.searcherId)
    if (!ws || target.searchers.get(ws)?.jobId !== job.jobId)
      scheduler.removeJob(job.jobId)
  }

  let maxLease = 0
  const orphanedVols: Array<[CfWebSocket, VolunteerAttachment]> = []
  for (const [ws, att] of vols) {
    if (
      att.quarantined ||
      guards.isQuarantined(att.contributor, att.clientHash, now)
    ) {
      att.quarantined = true
      att.lease = undefined
      safeSerializeAttachment(ws, att)
      safeClose(ws, 4003, 'Quarantined')
      continue
    }
    for (const h of att.rejectorHashes ?? []) guards.recordRejector(att.id, h)
    target.volunteers.set(ws, att)
    if (!att.lease) continue
    maxLease = Math.max(maxLease, att.lease.leaseId)
    if (att.lease.canary) continue
    const job = scheduler.jobs.get(att.lease.jobId)
    if (job) job.activeLeases++
    else {
      const orphanJobId = att.lease.jobId
      att.lease = undefined
      safeSerializeAttachment(ws, att)
      sendPoolJson(ws, { type: 'cancel', jobId: orphanJobId })
      orphanedVols.push([ws, att])
    }
  }
  scheduler.seedNextLease(Math.max(meta.nextLease, maxLease + 1))
  const pruned =
    loaded.migrated ||
    (original !== undefined && !isDeepStrictEqual(meta, original)) ||
    scheduler.jobs.size !== meta.jobIds.length ||
    scheduler
      .exportJobs()
      .some((job) => !isDeepStrictEqual(job, checkpoint.jobs.get(job.jobId)))
  return { pruned, orphanedVols, lastCreditFlush: meta.lastCreditFlush ?? 0 }
}
