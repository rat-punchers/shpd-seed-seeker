import type { PoolGuards } from './pool-canaries'
import type { PoolScheduler } from './pool-scheduler'
import {
  createRateRing,
  JOBS_KEY,
  jobStorageKey,
  type LegacyStoredPoolState,
  MAX_REISSUE_PERSIST,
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
import {
  type CfWebSocket,
  type DurableObjectState,
  type DurableObjectStorage,
  safeClose,
  safeSerializeAttachment,
} from './types'

export function hydratePoolJobs(
  jobs: Map<string, PoolJob>,
  stored: StoredPoolJob[]
) {
  jobs.clear()
  for (const row of stored)
    jobs.set(row.jobId, {
      ...row,
      actualComputeMs: row.actualComputeMs ?? 0,
      reissue: sanitizeReissue(row.reissue),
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

export function exportPoolJobs(jobs: Iterable<PoolJob>): StoredPoolJob[] {
  const out: StoredPoolJob[] = []
  for (const {
    reissue,
    activeLeases: _a,
    rateRing: _r,
    failedVolunteers: _f,
    excludedVolunteers: _e,
    spotChecks: _sc,
    recentEmpty: _re,
    matchSamples: _ms,
    ...rest
  } of jobs)
    out.push(
      reissue.length
        ? { ...rest, reissue: reissue.slice(0, MAX_REISSUE_PERSIST) }
        : rest
    )
  return out
}

export interface LoadedPoolStorage {
  meta: StoredPoolMeta
  jobs: StoredPoolJob[]
  migrated: boolean
}

/** Load per-job KV keys + bounded meta, migrating legacy `jobs` key if present. */
export async function loadPoolStorage(
  storage: DurableObjectStorage
): Promise<LoadedPoolStorage> {
  const meta = await storage.get<StoredPoolMeta>(META_KEY)
  if (meta && typeof meta === 'object') {
    const jobIds = Array.isArray(meta.jobIds)
      ? meta.jobIds.filter((id): id is string => typeof id === 'string')
      : []
    const loaded = await Promise.all(
      jobIds.map((id) => storage.get<StoredPoolJob>(jobStorageKey(id)))
    )
    const jobs = loaded.filter((j): j is StoredPoolJob => Boolean(j))
    return { meta: { ...meta, jobIds }, jobs, migrated: false }
  }
  const legacy = await storage.get<StoredPoolJob[] | LegacyStoredPoolState>(
    JOBS_KEY
  )
  if (!legacy)
    return { meta: { nextLease: 1, jobIds: [] }, jobs: [], migrated: false }
  const state: LegacyStoredPoolState = Array.isArray(legacy)
    ? { jobs: legacy }
    : legacy
  const jobs = Array.isArray(state.jobs) ? state.jobs : []
  return {
    meta: {
      nextLease: state.nextLease ?? 1,
      jobIds: jobs.map((j) => j.jobId),
      credits: state.credits,
      spentSalts: state.spentSalts,
    },
    jobs,
    migrated: true,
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
  return {
    nextLease,
    jobIds: jobs.map((j) => j.jobId),
    ...(credits.length ? { credits } : {}),
    ...(guards.spentSalts.size ? { spentSalts: [...guards.spentSalts] } : {}),
    ...(guards.leaseReceipts.size
      ? { receipts: guards.exportReceipts(now) }
      : {}),
    ...(guards.quarantined.size
      ? { quarantined: [...guards.quarantined] }
      : {}),
    ...(guards.rejectors.size ? { rejectors: guards.exportRejectors() } : {}),
    ...(lastCreditFlush > 0 ? { lastCreditFlush } : {}),
  }
}

/** Persist each active job under `job:<id>` and bounded metadata under `meta`. */
export async function savePoolStorage(
  storage: DurableObjectStorage,
  persistedJobIds: Set<string>,
  jobs: StoredPoolJob[],
  meta: StoredPoolMeta,
  clearLegacy = false
): Promise<void> {
  const activeIds = new Set(jobs.map((j) => j.jobId))
  const ops: Promise<unknown>[] = []
  for (const oldId of [...persistedJobIds]) {
    if (!activeIds.has(oldId)) {
      ops.push(storage.delete(jobStorageKey(oldId)))
      persistedJobIds.delete(oldId)
    }
  }
  for (const job of jobs) {
    ops.push(storage.put<StoredPoolJob>(jobStorageKey(job.jobId), job))
    persistedJobIds.add(job.jobId)
  }
  const hasMeta =
    meta.jobIds.length > 0 ||
    Boolean(meta.credits?.length) ||
    Boolean(meta.spentSalts?.length) ||
    Boolean(meta.receipts?.length) ||
    Boolean(meta.quarantined?.length) ||
    Boolean(meta.rejectors?.length)
  if (hasMeta) ops.push(storage.put<StoredPoolMeta>(META_KEY, meta))
  else ops.push(storage.delete(META_KEY))
  if (clearLegacy) ops.push(storage.delete(JOBS_KEY))
  await Promise.all(ops)
}

export interface HydrateTarget {
  ctx: DurableObjectState
  scheduler: PoolScheduler
  guards: PoolGuards
  volunteers: Map<CfWebSocket, VolunteerAttachment>
  searchers: Map<CfWebSocket, SearcherAttachment>
  searcherById: Map<string, CfWebSocket>
  credits: Map<string, number>
  persistedJobIds: Set<string>
}

export interface HydrateResult {
  pruned: boolean
  orphanedVols: Array<[CfWebSocket, VolunteerAttachment]>
  lastCreditFlush: number
}

/** Hydrate searchers first, prune orphaned jobs, then hydrate volunteers & lease counter. */
export function hydratePoolSockets(
  target: HydrateTarget,
  loaded: LoadedPoolStorage,
  now: number
): HydrateResult {
  const { meta, jobs } = loaded
  for (const job of jobs) target.persistedJobIds.add(job.jobId)
  target.scheduler.hydrateJobs(jobs)
  if (Array.isArray(meta.credits)) {
    for (const [id, tested] of meta.credits)
      if (typeof id === 'string' && typeof tested === 'number' && tested > 0)
        target.credits.set(id, tested)
  }
  target.guards.restoreSalts(meta.spentSalts, now)
  target.guards.restoreReceipts(meta.receipts, now)
  target.guards.restoreQuarantined(meta.quarantined, now)
  target.guards.restoreRejectors(meta.rejectors)

  const vols: Array<[CfWebSocket, VolunteerAttachment]> = []
  for (const ws of target.ctx.getWebSockets()) {
    const att = readPoolAttachment(ws)
    if (!att) {
      safeClose(ws, 4003, 'Session expired')
      continue
    }
    if (att.kind === 'searcher') {
      target.searchers.set(ws, att)
      target.searcherById.set(att.id, ws)
    } else if (att.kind === 'volunteer') {
      vols.push([ws, att])
    }
  }

  let pruned = loaded.migrated
  for (const job of [...target.scheduler.jobs.values()]) {
    if (!target.searcherById.has(job.searcherId)) {
      target.scheduler.removeJob(job.jobId)
      pruned = true
    }
  }

  let maxLease = 0
  const orphanedVols: Array<[CfWebSocket, VolunteerAttachment]> = []
  for (const [ws, att] of vols) {
    if (
      att.quarantined ||
      target.guards.isQuarantined(att.contributor, att.clientHash, now)
    ) {
      att.quarantined = true
      att.lease = undefined
      safeSerializeAttachment(ws, att)
      safeClose(ws, 4003, 'Quarantined')
      continue
    }
    if (Array.isArray(att.rejectorHashes)) {
      for (const h of att.rejectorHashes)
        target.guards.recordRejector(att.id, h)
    }
    target.volunteers.set(ws, att)
    if (!att.lease) continue
    maxLease = Math.max(maxLease, att.lease.leaseId)
    if (att.lease.canary) continue
    const job = target.scheduler.jobs.get(att.lease.jobId)
    if (job) {
      job.activeLeases++
    } else {
      const orphanJobId = att.lease.jobId
      att.lease = undefined
      safeSerializeAttachment(ws, att)
      sendPoolJson(ws, { type: 'cancel', jobId: orphanJobId })
      orphanedVols.push([ws, att])
    }
  }
  target.scheduler.seedNextLease(Math.max(meta.nextLease ?? 1, maxLease + 1))
  return {
    pruned,
    orphanedVols,
    lastCreditFlush:
      typeof meta.lastCreditFlush === 'number' ? meta.lastCreditFlush : 0,
  }
}
