import type { Contribution } from '../../src/features/environments/community'
import {
  type Command,
  type HostEvent,
  MAX_FRAME_BYTES,
  parseReport,
  type Report,
} from '../../src/features/environments/protocol'

export { isRateSpoofed, readSummary } from './public-summary'

export const MAX_CREDIT_PER_DRAIN = 15_000_000
export const MAX_HELPER_SEEDS_PER_SEC = 250_000
export const MAX_TRACKED_SLOTS_PER_MEMBER = 64
export const MAX_TRACKED_LEASES = 512
export const MAX_PENDING_CREDITS = 256
const CONTRIBUTOR_IDLE_MS = 60_000

interface Job {
  job: number
  cursor: number
  end: number
  issuedAt: number
  lastAt: number
  credited: number
}

interface ContributorBucket {
  lastAt: number
  tokens: number
}

export interface ActivitySnapshot {
  jobs?: Array<{ id: string; slot: number; job: Job }>
  credits?: Array<[string, number]>
  contributors?: Array<[string, ContributorBucket]>
}

/** At most one lease per live helper slot. Credit only contiguous reports
 * forwarded to the host for that exact lease. */
export class PublicActivity {
  private jobs = new Map<string, Map<number, Job>>()
  private credits = new Map<string, number>()
  private contributors = new Map<string, ContributorBucket>()
  private dirty = false

  private totalLeases() {
    let total = 0
    for (const slots of this.jobs.values()) total += slots.size
    return total
  }

  hasCredits() {
    return this.credits.size > 0
  }

  takeDirty() {
    const changed = this.dirty
    this.dirty = false
    return changed
  }

  command(id: string, command: Command, now = Date.now()) {
    if (command.type === 'stop') {
      if (command.slot === undefined) this.forget(id)
      else {
        const slots = this.jobs.get(id)
        if (slots?.delete(command.slot)) {
          if (slots.size === 0) this.jobs.delete(id)
          this.dirty = true
        }
      }
      return
    }
    if (
      typeof command.queryJson !== 'string' ||
      command.queryJson.trim().length === 0
    )
      return
    let slots = this.jobs.get(id)
    const replacing = slots?.has(command.slot) ?? false
    if (!replacing) {
      if ((slots?.size ?? 0) >= MAX_TRACKED_SLOTS_PER_MEMBER) return
      if (this.totalLeases() >= MAX_TRACKED_LEASES) return
    }
    if (!slots) {
      slots = new Map()
      this.jobs.set(id, slots)
    }
    slots.set(command.slot, {
      job: command.job,
      cursor: command.range.startSeed,
      end: command.range.endSeedExclusive,
      issuedAt: now,
      lastAt: now,
      credited: 0,
    })
    this.dirty = true
  }

  private contributorBucket(
    contributor: string,
    issuedAt: number,
    now: number
  ) {
    let bucket = this.contributors.get(contributor)
    if (!bucket) {
      if (this.contributors.size >= MAX_PENDING_CREDITS) {
        for (const [k, b] of this.contributors)
          if (now - b.lastAt > CONTRIBUTOR_IDLE_MS) this.contributors.delete(k)
      }
      if (this.contributors.size >= MAX_PENDING_CREDITS) return undefined
      bucket = { lastAt: issuedAt, tokens: 0 }
      this.contributors.set(contributor, bucket)
    }
    if (issuedAt > bucket.lastAt) {
      bucket.tokens = 0
      bucket.lastAt = issuedAt
    }
    const dtSec = Math.max(0, (now - bucket.lastAt) / 1000)
    bucket.tokens = Math.min(
      MAX_CREDIT_PER_DRAIN,
      bucket.tokens + dtSec * MAX_HELPER_SEEDS_PER_SEC
    )
    bucket.lastAt = Math.max(bucket.lastAt, now)
    return bucket
  }

  report(id: string, contributor: string, report: Report, now = Date.now()) {
    const slots = this.jobs.get(id)
    if (!slots) return
    for (const [slot, lease] of slots) {
      if (lease.job !== report.job) continue
      if (
        report.type === 'failed' ||
        report.from !== lease.cursor ||
        report.to > lease.end
      ) {
        slots.delete(slot)
        if (slots.size === 0) this.jobs.delete(id)
        this.dirty = true
        return
      }
      lease.cursor = report.to
      const elapsedSec = Math.max(0, (now - lease.lastAt) / 1000)
      const totalSec = Math.max(0, (now - lease.issuedAt) / 1000)
      let delta = 0
      if (elapsedSec > 0 && totalSec > 0) {
        const stepCap = Math.floor(elapsedSec * MAX_HELPER_SEEDS_PER_SEC)
        const totalRem = Math.max(
          0,
          Math.floor(totalSec * MAX_HELPER_SEEDS_PER_SEC) - lease.credited
        )
        const bucket = this.contributorBucket(contributor, lease.issuedAt, now)
        const contribCap = bucket ? Math.floor(bucket.tokens) : 0
        delta = Math.min(
          report.to - report.from,
          stepCap,
          totalRem,
          contribCap,
          MAX_CREDIT_PER_DRAIN
        )
        if (bucket && delta > 0)
          bucket.tokens = Math.max(0, bucket.tokens - delta)
      }
      lease.lastAt = Math.max(lease.lastAt, now)
      lease.credited += delta
      if (lease.cursor === lease.end) {
        slots.delete(slot)
        if (slots.size === 0) this.jobs.delete(id)
      }
      if (delta > 0) {
        const prev = this.credits.get(contributor)
        if (prev !== undefined || this.credits.size < MAX_PENDING_CREDITS) {
          this.credits.set(
            contributor,
            Math.min(MAX_CREDIT_PER_DRAIN, (prev ?? 0) + delta)
          )
        }
      }
      this.dirty = true
      return
    }
  }

  forget(id?: string) {
    if (id) {
      if (this.jobs.delete(id)) this.dirty = true
    } else if (this.jobs.size > 0) {
      this.jobs.clear()
      this.dirty = true
    }
  }

  drain(): Contribution[] {
    const batch = Array.from(this.credits, ([id, tested]) => ({ id, tested }))
    if (this.credits.size > 0) {
      this.credits.clear()
      this.dirty = true
    }
    return batch
  }

  restoreCredits(batch: Contribution[]) {
    for (const { id, tested } of batch) {
      if (!Number.isSafeInteger(tested) || tested <= 0) continue
      const prev = this.credits.get(id)
      if (prev === undefined && this.credits.size >= MAX_PENDING_CREDITS)
        continue
      this.credits.set(id, Math.min(MAX_CREDIT_PER_DRAIN, (prev ?? 0) + tested))
      this.dirty = true
    }
  }

  snapshot(): ActivitySnapshot | undefined {
    const jobs: Array<{ id: string; slot: number; job: Job }> = []
    for (const [id, slots] of this.jobs) {
      for (const [slot, job] of slots) jobs.push({ id, slot, job: { ...job } })
    }
    const credits = Array.from(this.credits.entries())
    const contributors = Array.from(this.contributors.entries()).map(
      ([k, b]): [string, ContributorBucket] => [k, { ...b }]
    )
    if (!jobs.length && !credits.length && !contributors.length)
      return undefined
    return {
      ...(jobs.length ? { jobs } : {}),
      ...(credits.length ? { credits } : {}),
      ...(contributors.length ? { contributors } : {}),
    }
  }

  restore(snapshot?: ActivitySnapshot) {
    this.jobs.clear()
    this.credits.clear()
    this.contributors.clear()
    this.dirty = false
    if (!snapshot) return
    let leaseCount = 0
    for (const entry of snapshot.jobs ?? []) {
      if (leaseCount >= MAX_TRACKED_LEASES) break
      let slots = this.jobs.get(entry.id)
      if ((slots?.size ?? 0) >= MAX_TRACKED_SLOTS_PER_MEMBER) continue
      if (!slots) {
        slots = new Map()
        this.jobs.set(entry.id, slots)
      }
      slots.set(entry.slot, {
        ...entry.job,
        issuedAt: entry.job.issuedAt ?? 0,
        lastAt: entry.job.lastAt ?? entry.job.issuedAt ?? 0,
        credited: entry.job.credited ?? 0,
      })
      leaseCount++
    }
    for (const [id, tested] of snapshot.credits ?? []) {
      if (this.credits.size >= MAX_PENDING_CREDITS) break
      if (Number.isSafeInteger(tested) && tested > 0)
        this.credits.set(id, Math.min(MAX_CREDIT_PER_DRAIN, tested))
    }
    for (const [id, b] of snapshot.contributors ?? []) {
      if (this.contributors.size >= MAX_PENDING_CREDITS) break
      if (
        b &&
        typeof b.lastAt === 'number' &&
        Number.isFinite(b.lastAt) &&
        typeof b.tokens === 'number' &&
        Number.isFinite(b.tokens)
      )
        this.contributors.set(id, {
          lastAt: b.lastAt,
          tokens: Math.max(0, Math.min(MAX_CREDIT_PER_DRAIN, b.tokens)),
        })
    }
  }
}

export function encodePeerReport(id: string, message: unknown): string | null {
  const report = parseReport(message)
  if (!report) return null
  const payload = JSON.stringify({
    type: 'report',
    id,
    report,
  } satisfies HostEvent)
  return Buffer.byteLength(payload, 'utf8') <= MAX_FRAME_BYTES ? payload : null
}
