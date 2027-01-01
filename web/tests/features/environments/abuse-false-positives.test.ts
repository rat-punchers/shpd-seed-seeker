import { expect, it } from 'bun:test'
import {
  seedToCode,
  validLabel,
} from '../../../src/features/environments/protocol'
import {
  MAX_PUBLIC_REMOTE_SLOTS,
  shareSlots,
} from '../../../src/features/environments/verify-remote'
import { stampPublicSummary } from '../../../worker/board-helpers'
import type { PoolContext } from '../../../worker/pool-handlers'
import { handlePoolVolunteerMessage } from '../../../worker/pool-handlers'
import { hasValidRoomTag, mintRoomId } from '../../../worker/pool-net'
import {
  IP_CREDIT_WINDOW_MS,
  MAX_CONTRIBUTORS_PER_IP,
  PoolIpCreditGuard,
} from '../../../worker/pool-quarantine'
import { PoolScheduler } from '../../../worker/pool-scheduler'
import { finishSpotCheck } from '../../../worker/pool-spotcheck'
import type { VolunteerAttachment } from '../../../worker/pool-state'
import { LobbySyncer } from '../../../worker/room-sync'
import * as h from './worker-harness'

// Each limit here protects the relay. These tests hold the other side: what
// honest people do must keep working.

const NOW = 1_760_000_000_000
const volunteer = (
  id: string,
  extra: Partial<VolunteerAttachment> = {}
): VolunteerAttachment => ({
  kind: 'volunteer',
  id,
  cores: 4,
  hasGpu: false,
  rate: 1_000,
  canariesPassed: 1,
  packetsDone: 1,
  nextCanaryAt: 100,
  ...extra,
})
function makeJob() {
  const scheduler = new PoolScheduler()
  const job = scheduler.addJob('job', 'searcher', '{}', 0, 1e-9, NOW)
  if (!job) throw new Error('Expected job')
  return { scheduler, job }
}

it('gives a new search to every free volunteer', () => {
  const { scheduler } = makeJob()
  for (let i = 0; i < 40; i++)
    expect(scheduler.issueLease(volunteer(`v${i}`), 40, NOW)).toBeDefined()
})

it('does not quarantine a volunteer whose dense spot-check hit the cap', () => {
  const { job } = makeJob()
  job.spotChecks.push({
    seed: 1_000,
    code: seedToCode(1_000),
    sourceLeaseId: 1,
    sourceVolId: 'source',
    confirmers: [],
    activeLeaseId: 2,
  })
  const vol = volunteer('honest')
  const matches = Array.from({ length: 256 }, (_, i) => ({
    value: 900 + i,
    code: seedToCode(900 + i),
  }))
  const res = finishSpotCheck(
    job,
    vol,
    { expectedSeed: 1_000, expectedCode: seedToCode(1_000) },
    { leaseId: 2, from: 900, to: 1_156, matches },
    256,
    1_000
  )
  expect(res.quarantine).toBeUndefined()
  expect(vol.quarantined).toBeUndefined()
  // Nor does it count as a pass.
  expect(job.spotChecks).toHaveLength(1)
  expect(vol.forceCanary).toBe(true)
  expect(res.creditBlocked).toBe(true)
})

it('keeps a device on a working search after one timeout', () => {
  const { scheduler, job } = makeJob()
  job.completedPackets = 1
  scheduler.recordJobTimeout('job', 'slept')
  expect(scheduler.pickJob(1, 'slept')).toBe(job)
  scheduler.recordJobFailure('job', 'broken')
  expect(scheduler.pickJob(1, 'broken')).toBeUndefined()
})

it('does not spread a quarantine to the other identity of a dropped socket', async () => {
  const { pool } = h.makeWorkerHarness()
  const ws = new h.FakeCfSocket()
  const vol = volunteer('housemate', {
    contributor: 'a'.repeat(16),
    clientHash: 'b'.repeat(16),
  })
  pool.volunteers.set(ws, vol)
  pool.guards.quarantine(undefined, vol.clientHash, Date.now())
  await handlePoolVolunteerMessage(
    pool as PoolContext,
    ws,
    vol,
    { type: 'done' },
    Date.now()
  )
  expect(ws.closed?.code).toBe(4003)
  expect(
    pool.guards.isQuarantined(vol.contributor, undefined, Date.now())
  ).toBe(false)
})

it('credits a full house on one IP, and frees places as people leave', () => {
  const guard = new PoolIpCreditGuard()
  for (let i = 0; i < MAX_CONTRIBUTORS_PER_IP; i++)
    expect(guard.allow('ip', `c${i}`, NOW)).toBe(true)
  expect(guard.allow('ip', 'late', NOW)).toBe(false)
  const later = NOW + IP_CREDIT_WINDOW_MS
  expect(guard.allow('ip', 'c0', later - 1)).toBe(true)
  expect(guard.allow('ip', 'late', later)).toBe(true)
})

it('accepts long titles in scripts that use many combining marks', () => {
  const vietnamese = 'Tìm nhẫn phú quý và đũa phép ở những tầng đầu tiên nhé'
  expect(vietnamese.normalize('NFD').match(/\p{M}/gu)?.length).toBeGreaterThan(
    16
  )
  expect(validLabel(vietnamese, 80)).toBe(true)
  expect(validLabel('धन की अंगूठी और जादुई छड़ी की खोज में मदद कीजिए', 80)).toBe(true)
})

it('keeps the real time of a find while its room stays listed', () => {
  const foundAt = NOW - 2 * 60 * 60_000
  const summary = {
    target: 'Ring of Wealth',
    run: 'r',
    phase: 'searching',
    tested: 100_000,
    matches: 1,
    rate: 1,
    seeds: [{ code: 'AAA-AAA-AAA', foundAt }],
  } as unknown as Parameters<typeof stampPublicSummary>[1]
  stampPublicSummary('room', summary, structuredClone(summary), 1, NOW)
  expect(summary.seeds[0]?.foundAt).toBe(foundAt)
})

it('shares public slots evenly instead of first come, first served', () => {
  const offers = new Map<string, number>(
    Array.from({ length: 8 }, (_, i) => [`big${i}`, 64] as const)
  )
  offers.set('small', 2)
  const shares = shareSlots(offers, MAX_PUBLIC_REMOTE_SLOTS)
  expect(shares.get('small')).toBe(2)
  for (let i = 0; i < 8; i++)
    expect(shares.get(`big${i}`)).toBeGreaterThanOrEqual(31)
  const total = [...shares.values()].reduce((a, b) => a + b, 0)
  expect(total).toBeLessThanOrEqual(MAX_PUBLIC_REMOTE_SLOTS)
})

it('checks room tags only when a real secret backs them', () => {
  const { env } = h.makeWorkerHarness()
  const room = mintRoomId(env)
  expect(room).toMatch(/^[\w-]{24}$/)
  expect(hasValidRoomTag(room, env)).toBe(true)
  env.POW_SECRET = 'real-private-server-secret-99999999'
  expect(hasValidRoomTag(room, env)).toBe(false)
  expect(hasValidRoomTag(mintRoomId(env), env)).toBe(true)
})

it('stays blocked after a failed sync until the back-off ends', async () => {
  const { env } = h.makeWorkerHarness()
  env.CLUSTER_LOBBY = {
    idFromName: (n: string) => n,
    get: () => ({ fetch: async () => new Response('', { status: 503 }) }),
  } as unknown as typeof env.CLUSTER_LOBBY
  const hub = {
    lobbyListing: () => ({ title: 'Test' }),
    activity: { drain: () => [], restoreCredits: () => {} },
  } as unknown as NonNullable<
    ReturnType<Parameters<LobbySyncer['sync']>[1]>['hub']
  >
  const syncer = new LobbySyncer()
  await syncer.sync(
    env,
    () => ({ roomId: 'a'.repeat(24), hub, wasListed: true }),
    () => {},
    async () => {}
  )
  expect(syncer.blocked(Date.now())).toBe(true)
  // The refresh alarm must wait too, or it retries four times a second.
  expect(syncer.due(true, Date.now(), 180_000)).toBe(false)
  expect(syncer.due(true, Date.now() + 16_000, 180_000)).toBe(true)
  // Going private does not wait.
  expect(syncer.mustUnlist('toggle', true, Date.now())).toBe(true)
  expect(syncer.mustUnlist('toggle', false, Date.now())).toBe(false)
  expect(syncer.pendingAt).toBeGreaterThan(Date.now())
  expect(syncer.blocked(Date.now() + 16_000)).toBe(false)
})

it('writes nothing when only the save time has moved on', async () => {
  const { pool, poolState } = h.makeWorkerHarness()
  pool.guards.quarantine('a'.repeat(16), undefined, Date.now())
  await pool.persistJobs()
  const { puts } = poolState.storage
  await Bun.sleep(5)
  await pool.persistJobs()
  expect(poolState.storage.puts).toBe(puts)
})
