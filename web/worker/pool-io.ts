import { randomBytes } from 'node:crypto'
import {
  MIN_LEASE_ALARM_MS,
  PENDING_TIMEOUT_MS,
  POOL_ALARM_MS,
  POW_SECRET_KEY,
  type PoolJob,
  readPoolAttachment,
  reverseCredits,
  type VolunteerAttachment,
} from './pool-state'
import {
  type CfWebSocket,
  type DurableObjectState,
  type DurableObjectStorage,
  safeClose,
  safeSerializeAttachment,
  type WorkerEnv,
} from './types'

const BURST_COMPUTE_MS = 45_000
const MAX_CONSECUTIVE_TIMEOUTS = 2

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
    list.length > 1 ? Math.max(1, Math.ceil(volunteers * 0.6)) : Infinity
  const activeByIp = new Map<string, number>()
  for (const j of all)
    if (j.clientHash)
      activeByIp.set(
        j.clientHash,
        (activeByIp.get(j.clientHash) ?? 0) + j.activeLeases
      )
  let best: PoolJob | undefined
  let bestScore = Infinity
  for (const job of list) {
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
  return best ?? list[0]
}

export function sweepTimedOutVolunteers(
  volunteers: Map<CfWebSocket, VolunteerAttachment>,
  releaseLease: (vol: VolunteerAttachment) => void,
  dispatchOne: (
    ws: CfWebSocket,
    vol: VolunteerAttachment,
    now: number,
    dirty?: boolean
  ) => void,
  now: number
): boolean {
  let dropped = false
  for (const [ws, vol] of [...volunteers]) {
    if (!vol.lease || now < vol.lease.expiresAt) continue
    releaseLease(vol)
    vol.consecutiveTimeouts = (vol.consecutiveTimeouts ?? 0) + 1
    if (vol.consecutiveTimeouts >= MAX_CONSECUTIVE_TIMEOUTS) {
      safeSerializeAttachment(ws, vol)
      safeClose(ws, 4003, 'Volunteer unresponsive')
      volunteers.delete(ws)
      dropped = true
    } else dispatchOne(ws, vol, now, true)
  }
  return dropped
}

export async function syncPoolAlarm(
  ctx: DurableObjectState,
  volunteers: Iterable<VolunteerAttachment>,
  hasJobsOrCredits: boolean,
  now: number
) {
  let earliest = Infinity
  for (const ws of ctx.getWebSockets()) {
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
  if (earliest === Infinity) return void (await ctx.storage.deleteAlarm())
  const existing = await ctx.storage.getAlarm()
  if (existing === null || Math.abs(existing - earliest) > 1_000)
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
    if (!res.ok) return null
    const data = (await res.json().catch(() => null)) as {
      wasm?: string
      native?: string
    } | null
    return data?.wasm && data.native
      ? { wasm: data.wasm, native: data.native }
      : null
  } catch {
    return null
  }
}

export async function pushPoolCredits(
  env: WorkerEnv,
  credits: Map<string, number>,
  rate: number,
  inFlight?: Map<string, number>
): Promise<boolean> {
  if (!credits.size) return true
  const snapshot: Array<{ id: string; tested: number }> = []
  for (const [id, tested] of credits)
    if (tested > 0) snapshot.push({ id, tested })
  if (!snapshot.length) {
    credits.clear()
    return true
  }
  const stub = env.CLUSTER_LOBBY.get(env.CLUSTER_LOBBY.idFromName('global'))
  for (const { id, tested } of snapshot) {
    reverseCredits(credits, id, tested)
    if (inFlight) inFlight.set(id, (inFlight.get(id) ?? 0) + tested)
  }
  try {
    const res = await stub.fetch('https://lobby.internal/credit', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ credits: snapshot, rate }),
    })
    if (res.ok) {
      inFlight?.clear()
      return true
    }
  } catch {
    // Merge snapshot back on transient failure.
  }
  inFlight?.clear()
  for (const { id, tested } of snapshot)
    credits.set(id, (credits.get(id) ?? 0) + tested)
  return false
}
