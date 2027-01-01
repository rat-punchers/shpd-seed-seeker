import { randomBytes, randomInt } from 'node:crypto'
import { MAX_PENDING_CREDITS } from '../scripts/cluster/public-activity'
import { MAX_PUBLIC_RATE } from '../src/features/environments/community'
import {
  MAX_POOL_PACKET_SEEDS,
  MIN_POOL_PACKET_SEEDS,
  type PoolStatusSnapshot,
} from '../src/features/environments/pool-protocol'
import { CREDIT_WINDOW_MS, MAX_CREDIT_PER_WINDOW } from './board'
import {
  createRateRing,
  jobRate,
  MIN_LEASE_ALARM_MS,
  PENDING_TIMEOUT_MS,
  POOL_ALARM_MS,
  POW_SECRET_KEY,
  type PoolJob,
  readPoolAttachment,
  reverseCredits,
  targetPacketMs,
  type VolunteerAttachment,
} from './pool-state'
import type {
  DurableObjectState,
  DurableObjectStorage,
  WorkerEnv,
} from './types'

const CREDIT_FLUSH_MS = 10 * 60_000

/** The lobby grants at most MAX_CREDIT_PER_WINDOW per flush, so a fast
 * volunteer's credit goes out early, before it reaches that cap. */
export function creditFlushDue(credits: Map<string, number>, age: number) {
  if (age >= CREDIT_FLUSH_MS) return true
  if (age < CREDIT_WINDOW_MS) return false
  for (const n of credits.values())
    if (n >= MAX_CREDIT_PER_WINDOW / 2) return true
  return false
}

const BURST_COMPUTE_MS = 45_000

export function computePacketSize(
  vol: VolunteerAttachment,
  packetMs: number,
  initialMaxSeeds: number
): { maxSeeds: number; size: number } {
  const empirical = vol.packetsDone > 0 && vol.rate > 0
  const maxSeeds = empirical ? MAX_POOL_PACKET_SEEDS : initialMaxSeeds
  const baseRate = empirical
    ? vol.rate
    : Math.max(250, Math.min(4, vol.cores) * 600)
  const size = Math.max(
    MIN_POOL_PACKET_SEEDS,
    Math.min(maxSeeds, Math.round((baseRate * packetMs) / 1000))
  )
  return { maxSeeds, size }
}

export function createPoolJob(
  jobs: Iterable<PoolJob>,
  jobId: string,
  searcherId: string,
  queryJson: string,
  probability: number | undefined,
  now: number,
  totalSeeds: number,
  clientHash?: string
): PoolJob {
  let minComputeMs = Infinity
  for (const j of jobs) minComputeMs = Math.min(minComputeMs, j.computeMs)
  return {
    jobId,
    searcherId,
    ...(clientHash ? { clientHash } : {}),
    queryJson,
    probability,
    // The client does not choose where volunteers start: a searcher could
    // otherwise aim them at ranges it has already scanned.
    cursor:
      totalSeeds > 81_920
        ? randomInt(16_384, totalSeeds - 65_536)
        : randomInt(totalSeeds),
    computeMs: Number.isFinite(minComputeMs) ? minComputeMs : 0,
    actualComputeMs: 0,
    matchesFound: 0,
    tested: 0,
    createdAt: now,
    rejectCount: 0,
    completedPackets: 0,
    reissue: [],
    activeLeases: 0,
    rateRing: createRateRing(),
    failedVolunteers: new Set(),
    timedOutVolunteers: new Set(),
    excludedVolunteers: new Set(),
    spotChecks: [],
    recentEmpty: [],
    matchSamples: [],
  }
}

export function buildPoolStatus(
  jobs: Iterable<PoolJob>,
  volunteers: VolunteerAttachment[],
  now: number
): PoolStatusSnapshot {
  let [activeHelpers, searches, rate] = [0, 0, 0]
  for (const v of volunteers) if (v.lease && !v.quarantined) activeHelpers++
  for (const job of jobs) {
    searches++
    rate += jobRate(job, now)
  }
  return {
    volunteers: volunteers.filter((v) => !v.quarantined).length,
    activeHelpers,
    searches,
    rate: Math.min(MAX_PUBLIC_RATE, rate),
    packetMs: targetPacketMs(volunteers.length),
  }
}

export function claimJobRange(
  job: PoolJob,
  size: number,
  totalSeeds: number
): { startSeed: number; endSeedExclusive: number } {
  const reused = job.reissue.shift()
  if (reused) {
    const startSeed = reused.startSeed
    const endSeedExclusive = Math.min(reused.endSeedExclusive, startSeed + size)
    if (endSeedExclusive < reused.endSeedExclusive)
      job.reissue.unshift({
        startSeed: endSeedExclusive,
        endSeedExclusive: reused.endSeedExclusive,
      })
    return { startSeed, endSeedExclusive }
  }
  const startSeed = job.cursor
  const endSeedExclusive = Math.min(totalSeeds, startSeed + size)
  job.cursor = endSeedExclusive >= totalSeeds ? 0 : endSeedExclusive
  return { startSeed, endSeedExclusive }
}

export function selectFairJob(
  jobs: Iterable<PoolJob>,
  volunteers: number,
  excludeVolId?: string
): PoolJob | undefined {
  const all = [...jobs]
  const list = all.filter(
    (j) =>
      !excludeVolId ||
      (!j.failedVolunteers.has(excludeVolId) &&
        !j.excludedVolunteers.has(excludeVolId))
  )
  if (!list.length) return undefined
  const hasZero = list.some((j) => j.matchesFound === 0)
  const maxShare =
    list.length > 1 ? Math.max(1, Math.ceil(volunteers * 0.4)) : Infinity
  const activeByIp = new Map<string, number>()
  for (const j of all)
    if (j.clientHash)
      activeByIp.set(
        j.clientHash,
        (activeByIp.get(j.clientHash) ?? 0) + j.activeLeases
      )
  let best: PoolJob | undefined
  let bestScore = Infinity
  let leastLoaded: PoolJob | undefined
  for (const job of list) {
    if (!leastLoaded || job.activeLeases < leastLoaded.activeLeases)
      leastLoaded = job
    if (
      list.length > 1 &&
      (job.activeLeases >= maxShare ||
        (job.clientHash && (activeByIp.get(job.clientHash) ?? 0) >= maxShare))
    )
      continue
    const weight =
      (job.computeMs < BURST_COMPUTE_MS ? 2 : 1) *
      (hasZero && job.matchesFound > 0 ? 0.5 : 1)
    const score = (job.computeMs + job.activeLeases * 15_000) / weight
    if (score < bestScore) {
      bestScore = score
      best = job
    }
  }
  return best ?? leastLoaded
}

export async function syncPoolAlarm(
  ctx: DurableObjectState,
  volunteers: Iterable<VolunteerAttachment>,
  hasJobsOrCredits: boolean,
  now: number
) {
  let earliest = Infinity
  for (const ws of ctx.getWebSockets()) {
    if (ws.readyState !== 1) continue
    const att = readPoolAttachment(ws)
    if (att?.kind === 'pending')
      earliest = Math.min(
        earliest,
        Math.max(now + 100, att.connectedAt + PENDING_TIMEOUT_MS)
      )
  }
  for (const vol of volunteers) {
    if (vol.lease && !vol.quarantined)
      earliest = Math.min(
        earliest,
        Math.max(now + MIN_LEASE_ALARM_MS, vol.lease.expiresAt)
      )
  }
  if (hasJobsOrCredits) earliest = Math.min(earliest, now + POOL_ALARM_MS)
  const existing = await ctx.storage.getAlarm()
  if (earliest === Infinity) {
    if (existing !== null) await ctx.storage.deleteAlarm()
    return
  }
  if (
    existing === null ||
    earliest < existing - 1_000 ||
    earliest - existing > 15_000
  )
    await ctx.storage.setAlarm(earliest)
}

export async function loadOrCreatePowSecret(
  storage: DurableObjectStorage,
  env: WorkerEnv
): Promise<string> {
  if (typeof env.POW_SECRET === 'string' && env.POW_SECRET.length >= 32)
    return env.POW_SECRET
  const stored = await storage.get<string>(POW_SECRET_KEY)
  if (typeof stored === 'string' && stored.length >= 32) return stored
  const generated = randomBytes(32).toString('hex')
  await storage.put(POW_SECRET_KEY, generated)
  return generated
}

export async function fetchEngineManifest(
  env: WorkerEnv
): Promise<{ wasm: string; native: string } | null> {
  try {
    const res = await env.ASSETS.fetch(
      new Request('https://assets.invalid/cluster-engine.json')
    )
    const data = res.ok
      ? ((await res.json().catch(() => null)) as {
          wasm?: string
          native?: string
        } | null)
      : null
    return typeof data?.wasm === 'string' &&
      /^[0-9a-f]{64}$/.test(data.wasm) &&
      typeof data.native === 'string' &&
      data.native.length > 0 &&
      data.native.length <= 128
      ? { wasm: data.wasm, native: data.native }
      : null
  } catch {
    return null
  }
}

export async function pushPoolCredits(
  env: WorkerEnv,
  credits: Map<string, number>,
  rate: number
): Promise<boolean> {
  if (!credits.size) return true
  const ids = [...credits.keys()]
  const stub = env.CLUSTER_LOBBY.get(env.CLUSTER_LOBBY.idFromName('global'))
  for (let i = 0; i < ids.length; i += MAX_PENDING_CREDITS) {
    const batch = []
    for (const id of ids.slice(i, i + MAX_PENDING_CREDITS)) {
      const tested = credits.get(id)
      if (!tested || tested <= 0) continue
      batch.push({ id, tested })
    }
    if (!batch.length) continue
    try {
      const res = await stub.fetch('https://lobby.internal/credit', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ credits: batch, rate }),
      })
      if (!res.ok) return false
    } catch {
      return false
    }
    // Keep in-flight credits in the bounded queue until acknowledged.
    // Deduct only the snapshot so new contributions survive the await.
    for (const { id, tested } of batch) reverseCredits(credits, id, tested)
  }
  return true
}
