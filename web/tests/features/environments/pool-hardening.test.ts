import { afterEach, expect, it, spyOn } from 'bun:test'
import * as pow from '../../../src/features/environments/pool-pow'
import { POOL_VERSION } from '../../../src/features/environments/pool-protocol'
import { TOTAL_SEEDS } from '../../../src/features/search/traversal'
import worker, { PoolHub } from '../../../worker/index'
import { JOB_PERSIST_MS } from '../../../worker/pool'
import {
  MAX_SPENT_SALTS,
  PoolGuards,
  seedToCode,
} from '../../../worker/pool-canaries'
import * as net from '../../../worker/pool-net'
import {
  MAX_JOB_SPOT_CHECKS,
  recordSpotCheckSeeds,
} from '../../../worker/pool-spotcheck'
import * as ps from '../../../worker/pool-state'
import * as h from './worker-harness'

const queryJson = '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}'
const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
const hello = {
  type: 'volunteer',
  version: POOL_VERSION,
  engine: h.WASM_HASH,
  cores: 2,
}
const send = (pool: PoolHub, ws: h.FakeCfSocket, data: unknown) =>
  pool.webSocketMessage(ws, JSON.stringify(data))
let verify: ReturnType<typeof spyOn> | undefined
afterEach(() => {
  verify?.mockRestore()
  verify = undefined
  sockets.restore()
  net.resetRateLimiter()
})

function setup() {
  const harness = h.makeWorkerHarness()
  const { pool, env } = harness
  verify = spyOn(pow, 'verifyPow').mockResolvedValue(true)
  const submit = async (fields = {}, hub = pool) => {
    const { challenge } = await pow.createChallenge(await pool.getPowSecret())
    const ws = await sockets.open(env, '192.0.2.10')
    await send(hub, ws, {
      type: 'submit',
      version: POOL_VERSION,
      engine: h.WASM_HASH,
      queryJson,
      startSeed: 0,
      probability: 1e-10,
      challenge,
      nonce: 'test',
      ...fields,
    })
    return ws
  }
  return { ...harness, submit }
}

it('spends proofs only on admission and rejects replays after wake', async () => {
  const { submit, pool, poolState, env } = setup()
  const { challenge } = await pow.createChallenge(await pool.getPowSecret())
  for (const fields of [
    { challenge: [challenge] },
    { nonce: 9 },
    { nonce: ['x'] },
    { nonce: 'x'.repeat(65) },
    { challenge: 'a'.repeat(257) },
  ])
    expect((await submit(fields)).closed?.code).toBe(4003)
  expect(verify).toHaveBeenCalledTimes(0)
  const duplicate = '{"requirements":[],"requirements":[{"kind":"ring"}]}'
  expect((await submit({ queryJson: duplicate, challenge })).closed?.code).toBe(
    4001
  )
  for (const fields of [
    { probability: 0 },
    { queryJson: queryJson.replace('ring_wealth', 'ring_of_wealth') },
    {
      queryJson: JSON.stringify({ ...JSON.parse(queryJson), fast_mode: false }),
    },
    ...[TOTAL_SEEDS, Number.MAX_SAFE_INTEGER, -1, 1.1, '1', null].map(
      (startSeed) => ({ startSeed })
    ),
  ])
    expect((await submit(fields)).closed?.code).toBe(4001)
  expect(pool.scheduler.jobs.size).toBe(0)
  expect(pool.guards.spentSalts.size).toBe(0)
  expect(verify).toHaveBeenCalledTimes(0)
  const good = await submit({ challenge, startSeed: TOTAL_SEEDS - 1 })
  expect(good.events()[0].type).toBe('accepted')
  expect(pool.guards.spentSalts.size).toBe(1)
  expect((await submit({ challenge })).closed?.code).toBe(4003)
  const awake = new PoolHub(poolState, env)
  expect((await submit({ challenge }, awake)).closed?.code).toBe(4003)
  expect(verify).toHaveBeenCalledTimes(1)
})

it('keeps unexpired proofs at capacity and reuses expired slots', () => {
  const guards = new PoolGuards()
  for (let i = 0; i < MAX_SPENT_SALTS; i++)
    guards.consumeSalt(String(i), 100 + i, 1)
  expect(guards.consumeSalt('next', 500, 2)).toBe(false)
  expect(guards.isSaltSpent('0', 2)).toBe(true)
  expect(guards.consumeSalt('next', 500, 100)).toBe(true)
  expect(guards.spentSalts.size).toBe(MAX_SPENT_SALTS)
})

it('requires matching codes and preserves disputed and active spots under churn', async () => {
  const { pool, submit } = setup()
  const job = pool.scheduler.jobs.get((await submit()).events()[0].jobId)
  if (!job) throw new Error('Missing job')
  const vol: ps.VolunteerAttachment = {
    kind: 'volunteer',
    id: 'v',
    cores: 1,
    hasGpu: false,
    rate: 0,
    packetsDone: 0,
    canariesPassed: 0,
  }
  const seed = { value: 1, code: seedToCode(1) }
  recordSpotCheckSeeds(job, 1, vol, [seed], { accusedVolId: 'accused' })
  recordSpotCheckSeeds(job, 2, { ...vol, id: 'x' }, [
    { ...seed, code: seedToCode(2) },
  ])
  expect(job.spotChecks[0]?.confirmers).toEqual([])
  for (let i = 2; i < 40; i++) {
    recordSpotCheckSeeds(job, i, vol, [{ value: i, code: seedToCode(i) }])
    const second = job.spotChecks[1]
    if (i === 2 && second) second.activeLeaseId = 99
    recordSpotCheckSeeds(job, i, { ...vol, id: String(i) }, [seed])
  }
  expect(job.spotChecks).toHaveLength(MAX_JOB_SPOT_CHECKS)
  expect(job.spotChecks[0]?.dispute?.accusedVolId).toBe('accused')
  expect(job.spotChecks[1]?.seed).toBe(2)
  expect(job.spotChecks[0]?.confirmers).toEqual([])
})

it('excludes failed synthetic work from job eviction', async () => {
  const { pool, submit, env } = setup()
  const jobId = (await submit()).events()[0].jobId
  for (let i = 0; i < 6; i++) {
    const ws = await sockets.open(env, `192.0.2.${20 + i}`)
    await send(pool, ws, hello)
    const vol = pool.volunteers.get(ws)
    if (!vol?.lease) throw new Error('Missing canary')
    const { canary, expectedSeed, expectedCode, ...base } = vol.lease
    if (!canary || expectedSeed === undefined || !expectedCode)
      throw new Error('Missing canary expectation')
    if (i % 3 === 1) vol.lease = { ...base, jobId, auditOf: { volId: 'other' } }
    if (i % 3 === 2)
      vol.lease = { ...base, jobId, spotCheck: { expectedSeed, expectedCode } }
    await send(pool, ws, {
      type: 'failed',
      jobId: vol.lease.jobId,
      leaseId: base.leaseId,
    })
  }
  expect(pool.scheduler.jobs.get(jobId)?.failedVolunteers.size).toBe(0)
})

it('rejects pre-handshake pong, invalid IDs, non-object frames and noisy sockets', async () => {
  const { env, pool } = h.makeWorkerHarness()
  for (const text of ['null', 'true', '"x"', '[]', '2'])
    expect(ps.parsePoolJson(text)).toBeNull()
  expect(ps.parsePoolJson('é'.repeat(41000))).toBe('too_large')
  const open = () => sockets.open(env, '198.51.100.17')
  const pending = await open()
  await pool.webSocketMessage(pending, 'pong')
  expect(pending.closed?.code).toBe(4001)
  const invalid = await open()
  await send(pool, invalid, { ...hello, id: 'a/b' })
  expect(invalid.closed?.code).toBe(4001)
  const noisy = await open()
  await send(pool, noisy, hello)
  for (let i = 0; i < 130; i++) await pool.webSocketMessage(noisy, 'pong')
  expect(noisy.closed?.code).toBe(4001)
  expect(pool.volunteers.has(noisy)).toBe(false)
})

it('keeps pending limits per IP and ignores closing sockets for alarms', async () => {
  const { env, poolState } = h.makeWorkerHarness()
  for (let i = 0; i < 8; i++) await sockets.open(env, '192.0.2.3')
  const req = h.makeRequest(`${h.ORIGIN}/cluster/pool`, {
    headers: { upgrade: 'websocket', 'cf-connecting-ip': '192.0.2.3' },
  })
  expect((await worker.fetch(req, env)).status).toBe(429)
  await sockets.open(env, '192.0.2.4')
  expect(poolState.sockets.length).toBe(9)
  for (const ws of poolState.sockets) ws.readyState = 2
  poolState.getWebSockets = () => poolState.sockets
  await ps.syncPoolAlarm(poolState, [], false, Date.now() + 10_000)
  expect(poolState.storage.alarmAt).toBeNull()
})

it('bounds unknown addresses, groups IPv6 /56, and filters unsafe page cursors and hashes', async () => {
  expect(net.allowRate('test', undefined, 1)).toBe(true)
  expect(net.allowRate('test', undefined, 1)).toBe(false)
  expect(net.allowRate('test', undefined, 1, new URL('http://localhost'))).toBe(
    true
  )
  const ip = net.normalizeClientIp
  expect(ip('2001:db8:1:12ff::2')).toBe(ip('2001:db8:1:1201::1'))
  expect(ip('2001:db8:1:12ff::2')).not.toBe(ip('2001:db8:1:1300::1'))
  for (const before of ['0', '1.1', '1e2', '9007199254740992', '-1']) {
    const dst = new URLSearchParams()
    net.copyLobbyParams(new URLSearchParams({ view: 'community', before }), dst)
    expect(dst.has('before')).toBe(false)
  }
  const { env } = h.makeWorkerHarness()
  env.ASSETS.fetch = async () =>
    Response.json({ wasm: 'A'.repeat(64), native: h.NATIVE_ENGINE })
  expect(await ps.fetchEngineManifest(env)).toBeNull()
})

it('saves only changed jobs, retries an alarm failure, and repairs storage on wake', async () => {
  const { pool, submit, poolState, env } = setup()
  const { storage } = poolState
  const a = (await submit()).events()[0].jobId
  const b = (await submit()).events()[0].jobId
  const job = pool.scheduler.jobs.get(a)
  if (!job) throw new Error('Missing job')
  const saved = storage.puts
  await pool.persistJobs()
  expect(storage.puts).toBe(saved)
  job.tested++
  await pool.persistJobs()
  expect(storage.puts).toBe(saved + 1)
  const key = ps.jobStorageKey(a)
  expect(storage.data.get(key)).toMatchObject({ tested: 1 })
  job.tested++
  const clock = spyOn(Date, 'now').mockReturnValue(Date.now() + JOB_PERSIST_MS)
  const put = spyOn(storage, 'put').mockRejectedValueOnce(new Error('io'))
  try {
    await pool.alarm()
    put.mockRestore()
    expect(storage.alarmAt).toBeGreaterThan(Date.now())
    await pool.alarm()
  } finally {
    put.mockRestore()
    clock.mockRestore()
  }
  expect(storage.data.get(key)).toMatchObject({ tested: 2 })
  ;(storage.data.get(key) as { queryJson: string }).queryJson = `  ${queryJson}`
  ;(storage.data.get(ps.jobStorageKey(b)) as { cursor: number }).cursor =
    TOTAL_SEEDS
  Object.assign(storage.data.get('meta') as object, {
    credits: [null, ['x', 1]],
    receipts: [null],
    rejectors: [[a, [1]]],
    spentSalts: [{}],
  })
  const awake = new PoolHub(poolState, env)
  await awake.alarm()
  expect([awake.scheduler.jobs.size, awake.credits.size]).toEqual([1, 0])
  expect(storage.data.get(key)).toMatchObject({ queryJson })
  expect(storage.data.has(ps.jobStorageKey(b))).toBe(false)
})

it('sends 256 credits at a time and restores only unsent batches on failure', async () => {
  const { env } = h.makeWorkerHarness()
  const credits = new Map<string, number>()
  for (let i = 0; i < 600; i++) credits.set(i.toString(16).padStart(16, '0'), 5)
  const batches: number[] = []
  env.CLUSTER_LOBBY.get = () => ({
    fetch: async (_input, init) => {
      batches.push(JSON.parse(String(init?.body)).credits.length)
      return new Response(null, { status: batches.length === 2 ? 503 : 200 })
    },
  })
  expect(await ps.pushPoolCredits(env, credits, 0)).toBe(false)
  expect(credits.size).toBe(344)
  expect(await ps.pushPoolCredits(env, credits, 0)).toBe(true)
  expect(credits.size).toBe(0)
  expect(batches).toEqual([256, 256, 256, 88])
})

it('drops malformed hibernation attachments before accepting work', async () => {
  const { env, pool } = h.makeWorkerHarness()
  const ws = await sockets.open(env, '192.0.2.99')
  await send(pool, ws, hello)
  const live = ws.deserializeAttachment() as ps.VolunteerAttachment
  expect(ps.readPoolAttachment(ws)?.kind).toBe('volunteer')
  for (const invalid of [
    { id: 'a/b' },
    { contributor: 1 },
    { clientHash: 'abc' },
    { rate: Infinity },
    { rate: -1 },
    { lease: { leaseId: 1 } },
    { cores: 0 },
  ]) {
    ws.serializeAttachment({ ...live, ...invalid })
    expect(ps.readPoolAttachment(ws)).toBeUndefined()
  }
})
