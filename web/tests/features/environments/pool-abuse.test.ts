import { afterEach, describe, expect, it, spyOn } from 'bun:test'
import * as wasm from '../../../src/engine/wasm'
import * as pow from '../../../src/features/environments/pool-pow'
import * as proto from '../../../src/features/environments/pool-protocol'
import {
  seedToCode,
  validLabel,
} from '../../../src/features/environments/protocol'
import { remoteMatchesValid } from '../../../src/features/environments/verify-remote'
import worker, { PoolHub } from '../../../worker/index'
import { CANARY_CASES } from '../../../worker/pool-canaries'
import { shouldGraduateJob } from '../../../worker/pool-graduation'
import { quarantineParty } from '../../../worker/pool-quarantine'
import {
  MIN_SPOT_CHECK_SPAN,
  pickEmptyAudit,
  pickSpotCheckLease,
} from '../../../worker/pool-spotcheck'
import type { PoolLease } from '../../../worker/pool-state'
import * as h from './worker-harness'

const QUERY = JSON.stringify({
  requirements: [
    { kind: 'ring', item: 'ring_wealth', upgrade: { at_least: 2 } },
  ],
  max_depth: 5,
})
const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
let verifySpy: ReturnType<typeof spyOn> | undefined
let wasmSpy: ReturnType<typeof spyOn> | undefined

afterEach(() => {
  verifySpy?.mockRestore()
  verifySpy = undefined
  wasmSpy?.mockRestore()
  wasmSpy = undefined
  sockets.restore()
})

const send = (pool: PoolHub, ws: h.FakeCfSocket, msg: unknown) =>
  pool.webSocketMessage(ws, JSON.stringify(msg))
const seedItem = (value: number) => ({
  code: seedToCode(value),
  value,
  selectedTrinket: null,
})
const doneMsg = (
  w: Pick<PoolLease, 'jobId' | 'leaseId' | 'startSeed' | 'endSeedExclusive'>,
  elapsedMs: number,
  vals: number[] = [],
  to = w.endSeedExclusive
) => ({
  type: 'done',
  jobId: w.jobId,
  leaseId: w.leaseId,
  from: w.startSeed,
  to,
  elapsedMs,
  matches: vals.map(seedItem),
})

describe('PoolHub & client abuse hardening', () => {
  it('serves /challenge and pong without hydrating SQLite and caps heartbeat floods', async () => {
    const { env, pool, poolState } = h.makeWorkerHarness()
    const chRes = await worker.fetch(
      h.makeRequest(`${h.ORIGIN}/cluster/pool/challenge`),
      env
    )
    expect(chRes.status).toBe(200)
    expect(poolState.storage.gets).toBe(1)

    const ws = await sockets.open(env, '203.0.113.20')
    await send(pool, ws, {
      type: 'volunteer',
      version: proto.POOL_VERSION,
      engine: h.WASM_HASH,
      cores: 2,
    })
    const woken = new PoolHub(poolState, env)
    const getsBefore = poolState.storage.gets
    await woken.webSocketMessage(ws, 'pong')
    expect(poolState.storage.gets).toBe(getsBefore)

    for (let i = 0; i < 13; i++) await woken.webSocketMessage(ws, 'ping')
    expect(ws.closed?.code).toBe(4001)
  })

  it('enforces partial-empty audits, spot-check floor, and quarantine sweep', async () => {
    verifySpy = spyOn(pow, 'verifyPow').mockResolvedValue(true)
    const { env, pool } = h.makeWorkerHarness()
    const ch = (await worker
      .fetch(h.makeRequest(`${h.ORIGIN}/cluster/pool/challenge`), env)
      .then((r) => r.json())) as pow.PowChallenge
    const sWs = await sockets.open(env, '198.51.100.2')
    await send(pool, sWs, {
      type: 'submit',
      version: proto.POOL_VERSION,
      engine: h.WASM_HASH,
      queryJson: QUERY,
      probability: 1e-9,
      startSeed: 0,
      challenge: ch.challenge,
      nonce: 'ok',
    })
    const jobId = sWs.events()[0].jobId as string
    const job = pool.scheduler.jobs.get(jobId)
    if (!job) throw new Error('Expected job')

    const v1 = await sockets.open(env, '198.51.100.30')
    const v2 = await sockets.open(env, '198.51.100.30')
    await send(pool, v1, {
      type: 'volunteer',
      version: proto.POOL_VERSION,
      engine: h.WASM_HASH,
      cores: 2,
      proof: '1'.repeat(64),
    })
    await send(pool, v2, {
      type: 'volunteer',
      version: proto.POOL_VERSION,
      engine: h.WASM_HASH,
      cores: 2,
      proof: '2'.repeat(64),
    })
    const c1 = v1.events()[1] as PoolLease & { queryJson: string }
    const cf = CANARY_CASES.find((c) => c.queryJson === c1.queryJson)
    if (!cf) throw new Error('Expected canary')
    await send(pool, v1, doneMsg(c1, 10, [cf.expectedSeed]))
    const work = v1.events()[2] as PoolLease
    const vol1 = pool.volunteers.get(v1)
    if (!vol1?.lease) throw new Error('Expected lease')
    vol1.lease.issuedAt -= 1_000
    await send(pool, v1, doneMsg(work, 1_000, [], work.endSeedExclusive - 1))
    expect(job.recentEmpty.length).toBe(1)

    const audit = pickEmptyAudit(
      job,
      {
        kind: 'volunteer',
        id: 'other',
        cores: 1,
        hasGpu: false,
        rate: 100,
        canariesPassed: 1,
        packetsDone: 1,
        clientHash: 'f'.repeat(16),
      },
      2_048,
      true
    )
    expect((audit?.endSeedExclusive ?? 0) - (audit?.startSeed ?? 0)).toBe(2_048)

    job.spotChecks.push({
      seed: 100_000,
      code: seedToCode(100_000),
      sourceLeaseId: 99,
      sourceVolId: 'src',
      confirmers: [],
    })
    const spot = pickSpotCheckLease(
      [job],
      {
        kind: 'volunteer',
        id: 'slow',
        cores: 1,
        hasGpu: false,
        rate: 10,
        canariesPassed: 1,
        packetsDone: 1,
        clientHash: 'e'.repeat(16),
      },
      500,
      256,
      5_429_503_678_976,
      Date.now(),
      30_000
    )
    expect(
      (spot?.lease.endSeedExclusive ?? 0) - (spot?.lease.startSeed ?? 0)
    ).toBeGreaterThanOrEqual(MIN_SPOT_CHECK_SPAN)

    quarantineParty(pool, vol1.contributor, vol1.clientHash, Date.now())
    expect(v1.closed?.code).toBe(4003)
    expect(v2.closed?.code).toBe(4003)

    job.matchSamples = [
      { leaseId: 1, party: 'ip:aaa', count: 256, at: Date.now() },
      { leaseId: 2, party: 'ip:bbb', count: 256, at: Date.now() },
    ]
    expect(shouldGraduateJob(job, Date.now())).not.toBeNull()
  })

  it('hardens validLabel and fast-fails remote verification', () => {
    expect(validLabel(' e\u0301 ', 1)).toBe(true)
    expect(validLabel(`a${'\u0301'.repeat(4)}`, 20)).toBe(false)
    expect(validLabel('a\u2800b', 20)).toBe(false)
    expect(validLabel('a\u3164b', 20)).toBe(false)

    const batch = Array.from({ length: 100 }, (_, i) => seedItem(i))
    wasmSpy = spyOn(wasm, 'verifyMatchesSync').mockReturnValue([])
    expect(remoteMatchesValid(QUERY, batch)).toBe(false)
    expect(wasmSpy).toHaveBeenCalledTimes(1)
    expect(wasmSpy.mock.calls[0]?.[1]).toHaveLength(3)
  })
})
