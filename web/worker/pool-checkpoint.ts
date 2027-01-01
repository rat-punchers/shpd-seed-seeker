import { isDeepStrictEqual } from 'node:util'
import { readPoolMeta } from './pool-meta'
import {
  JOBS_KEY,
  jobStorageKey,
  type LegacyStoredPoolState,
  MAX_POOL_JOBS,
  META_KEY,
  type StoredPoolJob,
  type StoredPoolMeta,
} from './pool-state'
import type { DurableObjectStorage } from './types'

/** Compare bounded, detached snapshots at checkpoint time. This catches
 * changes from every scheduler path without work on each packet or a second
 * serialization of the (potentially 64 KiB) query string. */
export class PoolCheckpoint {
  readonly jobs = new Map<string, StoredPoolJob | undefined>()
  meta?: StoredPoolMeta
  retryMeta = false

  reset() {
    this.jobs.clear()
    this.meta = undefined
    this.retryMeta = false
  }
}

function hasData(meta: StoredPoolMeta) {
  return Boolean(
    meta.jobIds.length ||
      meta.credits?.length ||
      meta.spentSalts?.length ||
      meta.receipts?.length ||
      meta.quarantined?.length ||
      meta.rejectors?.length
  )
}

export async function savePoolStorage(
  storage: DurableObjectStorage,
  saved: PoolCheckpoint,
  jobs: StoredPoolJob[],
  meta: StoredPoolMeta,
  clearLegacy = false
) {
  const active = new Set(meta.jobIds)
  const deletedJobs = [...saved.jobs.keys()].filter((id) => !active.has(id))
  const dirtyJobs = jobs.filter(
    (job) => !isDeepStrictEqual(saved.jobs.get(job.jobId), job)
  )
  const nextMeta = hasData(meta) ? meta : undefined
  // A newer timestamp alone is not worth a row write.
  const dirtyMeta =
    saved.retryMeta ||
    !isDeepStrictEqual(
      saved.meta && { ...saved.meta, savedAt: undefined },
      nextMeta && { ...nextMeta, savedAt: undefined }
    )
  const ops: Promise<unknown>[] = []
  try {
    for (const id of deletedJobs) ops.push(storage.delete(jobStorageKey(id)))
    for (const job of dirtyJobs)
      ops.push(storage.put(jobStorageKey(job.jobId), job))
    if (dirtyMeta)
      ops.push(
        nextMeta ? storage.put(META_KEY, nextMeta) : storage.delete(META_KEY)
      )
    if (clearLegacy) ops.push(storage.delete(JOBS_KEY))
    await Promise.all(ops)
  } catch (error) {
    // Some operations may already have landed. Retry even if a job is
    // removed or reverted to its previous value before the next save.
    for (const job of dirtyJobs) saved.jobs.set(job.jobId, undefined)
    saved.retryMeta = dirtyMeta
    throw error
  }
  for (const id of deletedJobs) saved.jobs.delete(id)
  for (const job of dirtyJobs) saved.jobs.set(job.jobId, job)
  saved.meta = nextMeta
  saved.retryMeta = false
}

export interface LoadedPoolStorage {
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
