import type { PoolContext } from './pool-handlers'
import * as ps from './pool-state'
import * as pst from './pool-storage'
import { sanitizeReissue, uint } from './pool-validation'
import {
  type CfWebSocket,
  type DurableObjectState,
  safeSerializeAttachment,
} from './types'

/** Progress since the last checkpoint. Cloudflare drops memory after ten idle
 * seconds, but socket attachments survive and cost no row writes. */
export interface JobProgress {
  cursor: number
  computeMs: number
  actualComputeMs: number
  matchesFound: number
  tested: number
  rejectCount: number
  completedPackets: number
  nextLease: number
  reissue: ps.SeedRange[]
  /** Recent [second, seeds] pairs behind the public rate. */
  rates: Array<[number, number]>
}

export function readProgress(raw: unknown): JobProgress | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return
  const p = raw as JobProgress
  const counts = [
    p.cursor,
    p.computeMs,
    p.actualComputeMs,
    p.matchesFound,
    p.tested,
    p.completedPackets,
    p.nextLease,
  ]
  if (
    !counts.every((n) => uint(n)) ||
    !uint(p.rejectCount, ps.MAX_REJECTS_PER_JOB)
  )
    return
  return {
    cursor: p.cursor,
    computeMs: p.computeMs,
    actualComputeMs: p.actualComputeMs,
    matchesFound: p.matchesFound,
    tested: p.tested,
    rejectCount: p.rejectCount,
    completedPackets: p.completedPackets,
    nextLease: p.nextLease,
    reissue: sanitizeReissue(p.reissue),
    rates: Array.isArray(p.rates)
      ? p.rates
          .slice(0, ps.RATE_WINDOW_SECS)
          .filter((r) => Array.isArray(r) && uint(r[0]) && uint(r[1]))
      : [],
  }
}

const signatures = new WeakMap<CfWebSocket, string>()

const signature = (job: ps.PoolJob) =>
  [
    job.cursor,
    job.tested,
    job.computeMs,
    job.matchesFound,
    job.rejectCount,
    job.completedPackets,
    job.reissue.length,
    job.reissue.reduce((sum, range) => sum + range.startSeed, 0),
  ].join()

export function saveProgress(ctx: PoolContext, now: number) {
  const oldest = Math.floor(now / 1000) - ps.RATE_WINDOW_SECS
  for (const [ws, searcher] of ctx.searchers) {
    const job = searcher.jobId && ctx.scheduler.jobs.get(searcher.jobId)
    if (!job) continue
    const key = signature(job)
    if (signatures.get(ws) === key) continue
    const rates: JobProgress['rates'] = []
    for (const [slot, sec] of job.rateRing.secs.entries())
      if (sec > oldest) rates.push([sec, job.rateRing.tested[slot] ?? 0])
    searcher.progress = {
      cursor: job.cursor,
      computeMs: job.computeMs,
      actualComputeMs: job.actualComputeMs,
      matchesFound: job.matchesFound,
      tested: job.tested,
      rejectCount: job.rejectCount,
      completedPackets: job.completedPackets,
      nextLease: ctx.scheduler.getNextLease(),
      reissue: job.reissue.slice(0, ps.MAX_REISSUE_PERSIST),
      rates,
    }
    if (safeSerializeAttachment(ws, searcher)) signatures.set(ws, key)
  }
}

export function resetPool(ctx: PoolContext) {
  ctx.scheduler.jobs.clear()
  ctx.volunteers.clear()
  ctx.searchers.clear()
  ctx.searcherById.clear()
  ctx.credits.clear()
  ctx.guards.clear()
}

/** Call once after sockets and the stored checkpoint are restored. */
export function restoreProgress(ctx: PoolContext) {
  for (const { jobId, progress } of ctx.searchers.values()) {
    const job = jobId && ctx.scheduler.jobs.get(jobId)
    if (!job || !progress) continue
    const { nextLease, rates, ...rest } = progress
    Object.assign(job, rest, { reissue: [...rest.reissue] })
    for (const [sec, tested] of rates) {
      const slot = sec % ps.RATE_WINDOW_SECS
      job.rateRing.secs[slot] = sec
      job.rateRing.tested[slot] = tested
    }
    ctx.scheduler.seedNextLease(nextLease)
  }
  for (const vol of ctx.volunteers.values()) addUnsaved(ctx, vol)
}

export function creditVolunteer(
  ctx: PoolContext,
  vol: ps.VolunteerAttachment,
  tested: number
) {
  if (!vol.contributor || tested <= 0) return
  ps.addCredits(ctx.credits, vol.contributor, tested)
  vol.credit = (vol.credit ?? 0) + tested
}

function addUnsaved(ctx: PoolContext, vol: ps.VolunteerAttachment) {
  if (vol.contributor && vol.credit)
    ps.addCredits(ctx.credits, vol.contributor, vol.credit)
}

/** Credit still held only by attachments, captured with the map it is in. */
export function unsavedCredits(ctx: PoolContext) {
  const held: Array<[CfWebSocket, ps.VolunteerAttachment, number]> = []
  for (const [ws, vol] of ctx.volunteers)
    if (vol.credit) held.push([ws, vol, vol.credit])
  return held
}

/** Storage now holds these credits, so the attachments must let go of them. */
export function clearSavedCredits(held: ReturnType<typeof unsavedCredits>) {
  for (const [ws, vol, saved] of held) {
    vol.credit = Math.max(0, (vol.credit ?? 0) - saved) || undefined
    safeSerializeAttachment(ws, vol)
  }
}

/** Empties a departing volunteer's attachment so that a later close event
 * cannot count it again. Returns whether its credit still needs saving. */
export function settleVolunteer(
  ctx: PoolContext,
  ws: CfWebSocket,
  vol: ps.VolunteerAttachment
) {
  const owed = Boolean(vol.credit)
  ctx.scheduler.releaseLease(vol)
  vol.credit = undefined
  ctx.volunteers.delete(ws)
  safeSerializeAttachment(ws, vol)
  return owed
}

/** A close can be the event that wakes the hub. The socket is no longer open,
 * so it was not restored, and its lease and credit exist only here. */
export function adoptClosedVolunteer(ctx: PoolContext, ws: CfWebSocket) {
  const att = ps.readPoolAttachment(ws)
  if (att?.kind !== 'volunteer' || att.quarantined) return
  if (!att.lease && !att.credit) return
  addUnsaved(ctx, att)
  const job = att.lease && ctx.scheduler.jobs.get(att.lease.jobId)
  if (job) job.activeLeases++
  return att
}

export async function loadAndHydratePool(
  ctx: PoolContext,
  state: DurableObjectState,
  checkpoint: pst.PoolCheckpoint
) {
  const now = Date.now()
  checkpoint.reset()
  resetPool(ctx)
  const loaded = await pst.loadPoolStorage(state.storage)
  const res = pst.hydratePoolSockets(
    { ...ctx, ctx: state, checkpoint },
    loaded,
    now
  )
  restoreProgress(ctx)
  for (const [ws, vol] of res.orphanedVols) ctx.dispatchOne(ws, vol, now, false)
  return {
    migrated: loaded.migrated,
    pruned: res.pruned,
    savedAt: res.savedAt || now,
    lastCreditFlush: res.lastCreditFlush || (ctx.credits.size > 0 ? 0 : now),
  }
}
