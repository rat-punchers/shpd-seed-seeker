import type { Command, Report } from '../../src/features/environments/protocol'
import {
  type ContributorBucket,
  type Job,
  restoreJob,
  validTime,
} from './activity-snapshot'
import {
  MAX_CONTRIBUTOR_BURST,
  MAX_CREDIT_PER_DRAIN,
  MAX_PENDING_CREDITS,
  MAX_TRACKED_SLOTS_PER_MEMBER,
  PublicActivity,
} from './public-activity'

export interface MemberState {
  jobs: Array<{ slot: number; job: Job }>
  /** Credit earned since the room was last written to storage. */
  credit?: number
  bucket?: ContributorBucket
}

/** Tracks what changed per member, so a cloud room can keep it on that
 * member's socket. A room loses its memory after ten idle seconds. */
export class MemberActivity extends PublicActivity {
  private changed = new Set<string>()
  private unsaved = new Map<string, number>()

  override command(id: string, command: Command, now = Date.now()) {
    super.command(id, command, now)
    this.changed.add(id)
  }

  override report(
    id: string,
    contributor: string,
    report: Report,
    now = Date.now()
  ) {
    const before = this.credits.get(contributor) ?? 0
    super.report(id, contributor, report, now)
    const earned = (this.credits.get(contributor) ?? 0) - before
    if (earned > 0) this.unsaved.set(id, (this.unsaved.get(id) ?? 0) + earned)
    this.changed.add(id)
  }

  override forget(id?: string) {
    for (const key of id ? [id] : this.jobs.keys()) this.changed.add(key)
    super.forget(id)
  }

  takeChanged() {
    const ids = this.changed
    this.changed = new Set()
    return ids
  }

  takeUnsaved() {
    const taken = this.unsaved
    this.unsaved = new Map()
    for (const id of taken.keys()) this.changed.add(id)
    return taken
  }

  restoreUnsaved(taken: Map<string, number>) {
    for (const [id, credit] of taken)
      this.unsaved.set(id, (this.unsaved.get(id) ?? 0) + credit)
  }

  exportMember(id: string, contributor?: string): MemberState {
    const bucket = contributor ? this.contributors.get(contributor) : undefined
    const credit = this.unsaved.get(id)
    return {
      jobs: Array.from(this.jobs.get(id) ?? [], ([slot, job]) => ({
        slot,
        job: { ...job },
      })),
      ...(credit ? { credit } : {}),
      ...(bucket ? { bucket: { ...bucket } } : {}),
    }
  }

  importMember(
    id: string,
    contributor: string | undefined,
    saved: MemberState | undefined,
    accept: (id: string, slot: number) => boolean
  ) {
    if (!saved || !Array.isArray(saved.jobs)) return
    const now = Date.now()
    const slots = new Map<number, Job>()
    for (const entry of saved.jobs.slice(0, MAX_TRACKED_SLOTS_PER_MEMBER)) {
      const job = entry && restoreJob({ id, ...entry }, now)
      if (job && accept(id, entry.slot)) slots.set(entry.slot, job)
    }
    if (slots.size) this.jobs.set(id, slots)
    else this.jobs.delete(id)
    if (!contributor) return
    const { credit, bucket } = saved
    const held = this.credits.get(contributor)
    if (
      Number.isSafeInteger(credit) &&
      credit &&
      credit > 0 &&
      (held !== undefined || this.credits.size < MAX_PENDING_CREDITS)
    ) {
      const total = Math.min(MAX_CREDIT_PER_DRAIN, (held ?? 0) + credit)
      this.credits.set(contributor, total)
      this.unsaved.set(id, total - (held ?? 0))
    }
    const known = this.contributors.get(contributor)
    if (
      bucket &&
      validTime(bucket.lastAt, now) &&
      Number.isFinite(bucket.tokens) &&
      (known
        ? bucket.lastAt > known.lastAt
        : this.contributors.size < MAX_PENDING_CREDITS)
    )
      this.contributors.set(contributor, {
        lastAt: bucket.lastAt,
        tokens: Math.max(0, Math.min(MAX_CONTRIBUTOR_BURST, bucket.tokens)),
      })
  }
}
