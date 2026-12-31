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
  max_depth: 5,
  requirements: [{ item: 'ring_of_wealth', upgrade: { at_least: 2 } }],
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
async function submitJob(pool: PoolHub, env: Env, ip: string) {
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
    startSeed: 0,
    challenge: ch.challenge,
    nonce: 'test-nonce',
  })
  return { ws, jobId: ws.events()[0].jobId as string }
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
  it('filters by predicted local Avg. per match across hardware speeds', () => {
    expect(CLIENT_WARMUP_MS).toBe(20_000)
    expect(CLIENT_MIN_WAIT_MS).toBe(300_000)
    expect(
      shouldUsePool({ matches: [{}], sessionBaseline: 0, rate: 100 }, 1e-12)
    ).toBe(false)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 1e9 }, 1e-9)
    ).toBe(false)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 6_000 }, 1e-5)
    ).toBe(false)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 1_000 }, 1 / 3e5)
    ).toBe(true)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 200 }, 1e-6)
    ).toBe(true)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 50_000 }, null)
    ).toBe(true)
    expect(
      shouldUsePool({ matches: [], sessionBaseline: 0, rate: 0 }, 1e-3)
    ).toBe(true)
  })

  it('defers during warm-up, skips fast runs, and resets cleanly on 1000 close', async () => {
    let fetches = 0
    Object.assign(globalThis, {
      WebSocket: FakeClientWs,
      fetch: async () => {
        fetches++
        return new Response(JSON.stringify({ challenge: 'abc', bits: 0 }))
      },
    })
    updateTabSearch(1, (s) => ({
      ...s,
      sessionId: 10,
      state: 'running',
      rate: 6_000,
      matches: [],
      sessionBaseline: 0,
    }))
    const fast = new PoolBoostClient(
      1,
      10,
      QUERY,
      0,
      1e-5,
      () => {},
      'https://example.test',
      15
    )
    await Bun.sleep(35)
    expect(fetches).toBe(0)
    fast.stop()

    updateTabSearch(1, (s) => ({ ...s, sessionId: 11, rate: 200 }))
    const slow = new PoolBoostClient(
      1,
      11,
      QUERY,
      0,
      1e-6,
      () => {},
      'https://example.test',
      15
    )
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
    const vetJob = pool.scheduler.jobs.get(vet.jobId)
    if (!vetJob) throw new Error('Expected veteran job')
    vetJob.computeMs = 60_000_000

    const { ws: sWs, jobId } = await submitJob(pool, env, '198.51.100.2')
    const job = pool.scheduler.jobs.get(jobId)
    if (!job) throw new Error('Expected job')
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

  it('keeps hard jobs running until MAX_POOL_JOB_MATCHES and graduates on alarm', async () => {
    const { env, pool } = h.makeWorkerHarness()
    const { ws: sWs, jobId } = await submitJob(pool, env, '203.0.113.5')
    const job = pool.scheduler.jobs.get(jobId)
    if (!job) throw new Error('Expected job')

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
