import {
  MAX_RANGE_SEEDS,
  MAX_WORKERS,
  validPeerId,
  validSlot,
} from '../../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../../src/features/search/traversal'

export interface Job {
  job: number
  cursor: number
  end: number
  issuedAt: number
  lastAt: number
  credited: number
}

export interface ContributorBucket {
  lastAt: number
  tokens: number
}

export interface ActivitySnapshot {
  jobs?: Array<{ id: string; slot: number; job: Job }>
  credits?: Array<[string, number]>
  contributors?: Array<[string, ContributorBucket]>
}

export const validContributor = (id: unknown): id is string =>
  typeof id === 'string' && /^[0-9a-f]{16}$/.test(id)

export const validTime = (time: number, now: number) =>
  Number.isSafeInteger(time) && time >= 0 && time <= now + 60_000

export function restoreJob(
  entry: { id: string; slot: number; job: Job },
  now: number
) {
  if (
    !entry?.job ||
    !validPeerId(entry.id) ||
    !validSlot(entry.slot, MAX_WORKERS)
  )
    return
  const { job, cursor, end, issuedAt, lastAt, credited } = entry.job
  if (
    !Number.isSafeInteger(job) ||
    job >= 0 ||
    !Number.isSafeInteger(cursor) ||
    cursor < 0 ||
    !Number.isSafeInteger(end) ||
    end <= cursor ||
    end > TOTAL_SEEDS ||
    end - cursor > MAX_RANGE_SEEDS ||
    !validTime(issuedAt, now) ||
    !validTime(lastAt, now) ||
    lastAt < issuedAt ||
    !Number.isSafeInteger(credited) ||
    credited < 0 ||
    credited > cursor ||
    credited + end - cursor > MAX_RANGE_SEEDS
  )
    return
  return { job, cursor, end, issuedAt, lastAt, credited }
}
