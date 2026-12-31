import { afterEach, describe, expect, it, spyOn } from 'bun:test'
import {
  $poolBoostStatus,
  CLIENT_MIN_WAIT_MS,
  CLIENT_WARMUP_MS,
  PoolBoostClient,
  shouldUsePool,
} from '../../../src/features/environments/pool-boost'
import * as pow from '../../../src/features/environments/pool-pow'
import * as proto from '../../../src/features/environments/pool-protocol'
import { initialCoordinatorState } from '../../../src/features/search/coordinator-state'
import { updateTabSearch } from '../../../src/features/search/tabs'
import worker, { type PoolHub } from '../../../worker/index'
import { CANARY_CASES, seedToCode } from '../../../worker/pool-canaries'
import {
  MATCH_SETTLE_MS,
  MAX_POOL_JOB_MATCHES,
  SERVER_MIN_MS_PER_MATCH,
  shouldGraduateJob,
} from '../../../worker/pool-searcher'
import type { PoolLease } from '../../../worker/pool-state'
import * as h from './worker-harness'

const QUERY = JSON.stringify({
  requirements: [
    { kind: 'ring', item: 'ring_wealth', upgrade: { at_least: 2 } },
  ],
  max_depth: 5,
})
type Env = ReturnType<typeof h.makeWorkerHarness>['env']
const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
const savedFetch = globalThis.fetch
const savedWs = globalThis.WebSocket
let verifySpy: ReturnType<typeof spyOn> | undefined

class FakeClientWs {
  static readonly OPEN = 1
  static readonly CLOSED = 3
  static instances: FakeClientWs[] = []
  readyState = FakeClientWs.OPEN
  private listeners = new Map<string, Set<(ev: unknown) => void>>()
  constructor(readonly url: string) {
    FakeClientWs.instances.push(this)
  }
  addEventListener(type: string, fn: (ev: unknown) => void) {
    const set = this.listeners.get(type) ?? new Set()
    set.add(fn)
    this.listeners.set(type, set)
  }
  emit(type: string, ev: unknown = {}) {
    for (const fn of this.listeners.get(type) ?? []) fn(ev)
  }
  send() {}
  close() {
    this.readyState = FakeClientWs.CLOSED
  }
}

afterEach(() => {
  verifySpy?.mockRestore()
  verifySpy = undefined
  sockets.restore()
  globalThis.fetch = savedFetch
  globalThis.WebSocket = savedWs
  FakeClientWs.instances = []
  $poolBoostStatus.set({ phase: 'idle', helpers: 0, rate: 0, tested: 0 })
  updateTabSearch(1, () => initialCoordinatorState())
})

const send = (pool: PoolHub, ws: h.FakeCfSocket, msg: unknown) =>
  pool.webSocketMessage(ws, JSON.stringify(msg))
const doneMsg = (w: PoolLease, elapsedMs: number, vals: number[] = []) => ({
  type: 'done',
  jobId: w.jobId,
  leaseId: w.leaseId,
  from: w.startSeed,
  to: w.endSeedExclusive,
  elapsedMs,
  matches: vals.map((v) => ({
    code: seedToCode(v),
    value: v,
    selectedTrinket: null,
  })),
})
const backdate = (pool: PoolHub, ws: h.FakeCfSocket, ms = 1_000) => {
  const lease = pool.volunteers.get(ws)?.lease
  if (lease) lease.issuedAt -= ms
}
async function submitJob(
  pool: PoolHub,
  env: Env,
  ip: string,
  probability: unknown = 1e-9,
  omitProbability = false
) {
  verifySpy ??= spyOn(pow, 'verifyPow').mockResolvedValue(true)
  const r = await worker.fetch(
    h.makeRequest(`${h.ORIGIN}/cluster/pool/challenge`),
    env
  )
  const ch = (await r.json()) as pow.PowChallenge
  const ws = await sockets.open(env, ip)
  await send(pool, ws, {
    type: 'submit',
    version: proto.POOL_VERSION,
    engine: h.WASM_HASH,
    queryJson: QUERY,
    ...(omitProbability ? {} : { probability }),
    startSeed: 0,
    challenge: ch.challenge,
    nonce: 'test-nonce',
  })
  return { ws, jobId: ws.events()[0]?.jobId as string | undefined }
}
async function joinReadyVol(pool: PoolHub, env: Env, ip: string, hex: string) {
  const ws = await sockets.open(env, ip)
  await send(pool, ws, {
    type: 'volunteer',
    version: proto.POOL_VERSION,
    engine: h.WASM_HASH,
    cores: 2,
    proof: hex.repeat(64),
  })
  const c = ws.events()[1] as PoolLease & { queryJson: string }
  const found = CANARY_CASES.find((e) => e.queryJson === c.queryJson)
  if (!found) return { ws, work: c }
  await send(pool, ws, doneMsg(c, 15, [found.expectedSeed]))
  return { ws, work: ws.events()[2] as PoolLease }
}

describe('Client 5-minute Avg. per match gate', () => {
  it('filters unknown probability and predicted local Avg. per match across hardware speeds', () => {
    expect(CLIENT_WARMUP_MS).toBe(20_000)
    expect(CLIENT_MIN_WAIT_MS).toBe(300_000)
    const cases: Array<[number, number, number | null | undefined, boolean]> = [
      [1, 100, 1e-12, false],
      [0, 1e9, 1e-9, false],
      [0, 6_000, 1e-5, false],
      [0, 50_000, null, false],
      [0, 50_000, undefined, false],
      [0, 200, 0, false],
      [0, 200, 1.5, false],
      [0, 1_000, 1 / 3e5, true],
      [0, 200, 1e-6, true],
      [0, 0, 1e-3, true],
    ]
    for (const [m, rate, prob, want] of cases)
      expect(
        shouldUsePool({ matches: Array(m), sessionBaseline: 0, rate }, prob)
      ).toBe(want)
  })

  it('defers during warm-up, skips unknown-probability or fast runs, and resets cleanly on 1000 close', async () => {
    let fetches = 0
    Object.assign(globalThis, {
      WebSocket: FakeClientWs,
      fetch: async () => {
        fetches++
        return new Response(JSON.stringify({ challenge: 'abc', bits: 1 }))
      },
    })
    const mkClient = (sid: number, prob: number | null, warmupMs: number) =>
      new PoolBoostClient(
        1,
        sid,
        QUERY,
        0,
        prob,
        () => {},
        'https://example.test',
        warmupMs
      )
    const unknown = mkClient(9, null, 0)
    await Bun.sleep(15)
    expect(fetches).toBe(0)
    unknown.stop()
    updateTabSearch(1, (s) => ({
      ...s,
      sessionId: 10,
      state: 'running',
      rate: 6_000,
      matches: [],
      sessionBaseline: 0,
    }))
    const fast = mkClient(10, 1e-5, 15)
    await Bun.sleep(35)
    expect(fetches).toBe(0)
    fast.stop()

    updateTabSearch(1, (s) => ({ ...s, sessionId: 11, rate: 200 }))
    const slow = mkClient(11, 1e-6, 15)
    expect(fetches).toBe(0)
    await Bun.sleep(40)
    expect(fetches).toBe(1)
    const ws = FakeClientWs.instances.at(-1)
    ws?.emit('open')
    ws?.emit('message', {
      data: JSON.stringify({ type: 'accepted', jobId: 'j1', volunteers: 2 }),
    })
    expect($poolBoostStatus.get().phase).toBe('active')
    ws?.emit('close', { code: 1000, reason: 'Query finds matches fast enough' })
    expect($poolBoostStatus.get().phase).toBe('idle')
    slow.stop()
  })
})

describe('Server 2-minute empirical auto-graduate guard', () => {
  it('graduates fast jobs cleanly after settle + 2 parties, using actualComputeMs', async () => {
    expect(SERVER_MIN_MS_PER_MATCH).toBe(120_000)
    const { env, pool } = h.makeWorkerHarness()
    const vet = await submitJob(pool, env, '198.51.100.1')
    const vetJob = vet.jobId ? pool.scheduler.jobs.get(vet.jobId) : undefined
    if (!vet.jobId || !vetJob) throw new Error('Expected veteran job')
    vetJob.computeMs = 60_000_000

    const { ws: sWs, jobId } = await submitJob(pool, env, '198.51.100.2')
    const job = jobId ? pool.scheduler.jobs.get(jobId) : undefined
    if (!jobId || !job) throw new Error('Expected job')
    expect(job.computeMs).toBe(60_000_000)
    expect(job.actualComputeMs).toBe(0)
    pool.scheduler.removeJob(vet.jobId)

    const v1 = await joinReadyVol(pool, env, '198.51.100.10', 'a')
    backdate(pool, v1.ws)
    const s0 = v1.work.startSeed
    await send(pool, v1.ws, doneMsg(v1.work, 1_000, [s0 + 1, s0 + 2, s0 + 3]))
    expect(sWs.closed).toBeUndefined()
    expect(shouldGraduateJob(job, Date.now() + MATCH_SETTLE_MS + 1)).toBeNull()

    const v2 = await joinReadyVol(pool, env, '198.51.100.11', 'b')
    const l2 = pool.volunteers.get(v2.ws)?.lease
    if (!l2) throw new Error('Expected v2 lease')
    l2.spotCheck = undefined
    backdate(pool, v2.ws)
    await send(pool, v2.ws, doneMsg(l2, 1_000, [l2.startSeed + 5]))
    expect(sWs.closed).toBeUndefined()

    await send(pool, sWs, { type: 'reject', jobId, leaseId: l2.leaseId })
    expect(shouldGraduateJob(job, Date.now() + MATCH_SETTLE_MS + 1)).toBeNull()

    const v3 = await joinReadyVol(pool, env, '198.51.100.12', 'c')
    const l3 = pool.volunteers.get(v3.ws)?.lease
    if (!l3) throw new Error('Expected v3 lease')
    l3.spotCheck = undefined
    backdate(pool, v3.ws)
    await send(pool, v3.ws, doneMsg(l3, 1_000, [l3.startSeed + 9]))
    for (const s of job.matchSamples) s.at -= MATCH_SETTLE_MS + 1

    const next = pool.volunteers.get(v1.ws)?.lease
    if (!next) throw new Error('Expected v1 next lease')
    next.spotCheck = undefined
    backdate(pool, v1.ws)
    await send(pool, v1.ws, doneMsg(next, 1_000, []))
    expect(sWs.closed?.code).toBe(1000)
    expect(sWs.events().some((e) => e.type === 'error')).toBe(false)
    expect(pool.scheduler.jobs.has(jobId)).toBe(false)
  })

  it('rejects unknown-probability submits and graduates hard jobs at MAX_POOL_JOB_MATCHES on alarm', async () => {
    const { env, pool } = h.makeWorkerHarness()
    const omitted = await submitJob(pool, env, '203.0.113.4', undefined, true)
    expect(omitted.ws.closed?.code).toBe(4001)
    for (const bad of [null, 0, -0.1, 1.1]) {
      const rej = await submitJob(pool, env, '203.0.113.4', bad)
      expect(rej.ws.closed?.code).toBe(4001)
      expect(rej.ws.events()[0]?.type).toBe('error')
    }
    expect(pool.scheduler.jobs.size).toBe(0)

    const { ws: sWs, jobId } = await submitJob(pool, env, '203.0.113.5')
    const job = jobId ? pool.scheduler.jobs.get(jobId) : undefined
    if (!jobId || !job) throw new Error('Expected job')

    const old = Date.now() - MATCH_SETTLE_MS - 1_000
    job.actualComputeMs = 15 * 60_000
    job.matchSamples = [
      { leaseId: 1, party: 'ip:aaa', count: 2, at: old },
      { leaseId: 2, party: 'ip:bbb', count: 1, at: old },
    ]
    expect(shouldGraduateJob(job, Date.now())).toBeNull()

    job.actualComputeMs = 30 * 60_000
    job.matchSamples.push({
      leaseId: 3,
      party: 'ip:bbb',
      count: MAX_POOL_JOB_MATCHES - 3,
      at: old,
    })
    expect(shouldGraduateJob(job, Date.now())).toBe('Pool match cap reached')

    await pool.alarm()
    expect(sWs.closed?.code).toBe(1000)
    expect(sWs.events().some((e) => e.type === 'error')).toBe(false)
    expect(pool.scheduler.jobs.has(jobId)).toBe(false)
  })
})
