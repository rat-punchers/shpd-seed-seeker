import { isDeepStrictEqual } from 'node:util'
import {
  JOBS_KEY,
  jobStorageKey,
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
  const dirtyMeta = saved.retryMeta || !isDeepStrictEqual(saved.meta, nextMeta)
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
