import { valid_search_match } from '../../engine/pkg/seedfinder.js'
import type { ParsedSeed } from '../../engine/types'
import { RESULT_CAP } from '../search/coordinator-state'
import type { SeedRange } from '../search/traversal'
import { type Report, TIMEOUT_MS } from './protocol'

export const MAX_LEASE_DURATION_MS = 120_000

export interface Lease {
  id: string
  slot: number
  job: number
  range: SeedRange
  cursor: number
  issuedAt: number
  startedAt: number
  lastProgress: number
}

// Ordinary Find sessions use positive IDs. Negative IDs also identify stale
// cluster flushes after a pause, restart or worker reassignment.
let serial = 0
function nextJob() {
  if (serial === 0) {
    const [hi = 0, lo = 0] = crypto.getRandomValues(new Uint32Array(2))
    serial = (hi & 0xfffff) * 2 ** 32 + lo
  }
  return -++serial
}

function validMatches(matches: ParsedSeed[], from: number, to: number) {
  if (!Array.isArray(matches) || matches.length > RESULT_CAP) return false
  let last = from - 1
  try {
    for (const { code, value, selectedTrinket } of matches) {
      if (
        !Number.isSafeInteger(value) ||
        value <= last ||
        value >= to ||
        typeof code !== 'string' ||
        (selectedTrinket !== null && typeof selectedTrinket !== 'string') ||
        !valid_search_match(code, value, selectedTrinket)
      )
        return false
      last = value
    }
    return true
  } catch {
    return false
  }
}

/** Pending ranges and uncommitted lease tails together form the ordinary
 * Find resume checkpoint. Completed jobs leave no bookkeeping behind. */
export class Ranges {
  private pending: SeedRange[]
  readonly active = new Map<number, Lease>()

  constructor(ranges: SeedRange[]) {
    this.pending = [...ranges]
  }

  take(id: string, slot: number, size: number, now: number): Lease | undefined {
    const first = this.pending[0]
    if (!first) return
    const { startSeed } = first
    const endSeedExclusive = Math.min(first.endSeedExclusive, startSeed + size)
    if (endSeedExclusive === first.endSeedExclusive) this.pending.shift()
    else this.pending[0] = { ...first, startSeed: endSeedExclusive }
    const lease = {
      id,
      slot,
      job: nextJob(),
      range: { startSeed, endSeedExclusive },
      issuedAt: now,
      startedAt: now,
      lastProgress: now,
      cursor: startSeed,
    }
    this.active.set(lease.job, lease)
    return lease
  }

  /** WebSocket delivery is ordered. A gap would lose the incremental matches
   * in a missing frame, so never credit a later count across one. */
  commit(id: string, report: Report, now: number) {
    const lease = this.active.get(report.job)
    if (!lease || lease.id !== id) return 'stale'
    if (report.type === 'failed') return 'failed'
    if (
      report.from !== lease.cursor ||
      !Number.isSafeInteger(report.to) ||
      report.to <= report.from ||
      report.to > lease.range.endSeedExclusive ||
      !validMatches(report.matches, report.from, report.to)
    )
      return 'invalid'
    lease.cursor = report.to
    lease.lastProgress = now
    if (lease.cursor === lease.range.endSeedExclusive)
      this.active.delete(lease.job)
    return lease
  }

  release(lease: Lease) {
    if (this.active.delete(lease.job))
      this.pending.unshift({ ...lease.range, startSeed: lease.cursor })
  }

  expired(
    now: number,
    idleTimeoutMs = TIMEOUT_MS,
    maxDurationMs = MAX_LEASE_DURATION_MS
  ): Lease[] {
    const out: Lease[] = []
    for (const lease of this.active.values()) {
      if (
        now - lease.lastProgress > idleTimeoutMs ||
        now - lease.issuedAt > maxDurationMs
      )
        out.push(lease)
    }
    return out
  }

  remaining() {
    return [
      ...Array.from(this.active.values(), ({ range, cursor }) => ({
        ...range,
        startSeed: cursor,
      })),
      ...this.pending,
    ]
  }
}

const MIN_ELAPSED_MS = 500
const MAX_CHUNK = 16_777_216
export const LOCAL_CHUNK_MS = 2_000
export const CLOUD_CHUNK_MS = 10_000
export const MAX_REMOTE_GROWTH = 4
export const MAX_REMOTE_CHUNK = 1_048_576
export const VELOCITY_MIN_SEEDS = 4_096
export const MAX_REMOTE_VELOCITY = 5_000_000

/** Detects an empty remote progress claim faster than physically plausible. */
export function implausibleRemoteSpeed(
  active: Lease,
  report: Extract<Report, { type: 'progress' }>,
  leaseHadMatch: boolean,
  now: number
) {
  if (
    report.matches.length ||
    report.from !== active.cursor ||
    !Number.isSafeInteger(report.to) ||
    report.to <= report.from ||
    report.to > active.range.endSeedExclusive
  )
    return false
  const total = leaseHadMatch
    ? report.to - report.from
    : report.to - active.range.startSeed
  return (
    total >= VELOCITY_MIN_SEEDS &&
    total * 1_000 > MAX_REMOTE_VELOCITY * Math.max(0, now - active.issuedAt)
  )
}

/** A short first assignment measures this slot. Aim for two seconds of
 * work locally/LAN and ten seconds over the cloud relay; slow queries still
 * report individual prefixes. */
export function nextSize(
  lease: Lease,
  now: number,
  max = MAX_CHUNK,
  targetMs = LOCAL_CHUNK_MS
) {
  const prev = lease.cursor - lease.range.startSeed
  const duration = Math.max(MIN_ELAPSED_MS, now - lease.startedAt)
  const perMs = prev / duration
  const cap =
    targetMs > LOCAL_CHUNK_MS
      ? Math.min(max, Math.max(8, prev * MAX_REMOTE_GROWTH))
      : max
  return Math.min(cap, Math.max(8, Math.round(perMs * targetMs)))
}
