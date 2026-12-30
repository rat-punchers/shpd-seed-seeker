import { describe, expect, it } from 'bun:test'
import { isRateSpoofed } from '../../../scripts/cluster/public-activity'
import { MAX_PUBLIC_RATE } from '../../../src/features/environments/community'
import * as pow from '../../../src/features/environments/pool-pow'
import * as proto from '../../../src/features/environments/pool-protocol'
import worker, { PoolHub } from '../../../worker/index'
import { CANARY_CASES, seedToCode } from '../../../worker/pool-canaries'
import * as h from './worker-harness'

const SAMPLE_QUERY = JSON.stringify({
  max_depth: 5,
  requirements: [{ item: 'ring_of_wealth', upgrade: { at_least: 2 } }],
})
type Env = ReturnType<typeof h.makeWorkerHarness>['env']
type Win = {
  jobId: string
  leaseId: number
  startSeed: number
  endSeedExclusive: number
}

function installSockets() {
  const created: h.FakeCfSocket[] = []
  const Original = globalThis.WebSocketPair
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
    constructor() {
      created.push(this[1])
    }
  } as unknown as typeof WebSocketPair
  return {
    open: async (env: Env, ip?: string) => {
      const headers: Record<string, string> = {
        origin: h.ORIGIN,
        upgrade: 'websocket',
      }
      if (ip) headers['cf-connecting-ip'] = ip
      const req = h.makeRequest(`${h.ORIGIN}/cluster/pool`, { headers })
      await worker.fetch(req, env)
      const ws = created.at(-1)
      if (!ws) throw new Error('Expected socket')
      return ws
    },
    restore: () => {
      globalThis.WebSocketPair = Original
    },
  }
}
async function solveChallenge(env: Env) {
  const url = `${h.ORIGIN}/cluster/pool/challenge`
  const res = await worker.fetch(h.makeRequest(url), env)
  expect(res.status).toBe(200)
  const ch = (await res.json()) as pow.PowChallenge
  return { ch, nonce: await pow.solvePow(ch.challenge, ch.bits) }
}
const canaryOf = (q: string) => {
  const f = CANARY_CASES.find((c) => c.queryJson === q)
  if (!f) throw new Error(`Unknown canary: ${q}`)
  return f
}
const seedItem = (v: number) => ({
  code: seedToCode(v),
  value: v,
  selectedTrinket: null,
})
const doneMsg = (w: Win, elapsedMs: number, vals: number[] = []) => ({
  type: 'done',
  jobId: w.jobId,
  leaseId: w.leaseId,
  from: w.startSeed,
  to: w.endSeedExclusive,
  elapsedMs,
  matches: vals.map(seedItem),
})
const submitMsg = (ch: string, nonce: string, startSeed = 0) => ({
  type: 'submit',
  version: proto.POOL_VERSION,
  engine: h.WASM_HASH,
  queryJson: SAMPLE_QUERY,
  startSeed,
  challenge: ch,
  nonce,
})
const backdate = (pool: PoolHub, ws: h.FakeCfSocket, ms: number) => {
  const lease = pool.volunteers.get(ws)?.lease
  if (lease) lease.issuedAt -= ms
}
const volHello = (cores = 2, proof?: string) => ({
  type: 'volunteer',
  version: proto.POOL_VERSION,
  engine: h.WASM_HASH,
  cores,
  ...(proof ? { proof } : {}),
})
const send = (pool: PoolHub, ws: h.FakeCfSocket, msg: unknown) =>
  pool.webSocketMessage(ws, JSON.stringify(msg))

describe('Pool PoW, query validation & done bounds', () => {
  it('verifies 32-byte HMAC PoW and rejects downgrade, bad nonce, or expiry', async () => {
    const now = 1_700_000_000_000
    const secret = 'test-server-secret-value-0123456789'
    const ch = await pow.createChallenge(secret, 8, now)
    expect(ch.challenge.split('.')[3]).toMatch(/^[0-9a-f]{64}$/)
    const n = await pow.solvePow(ch.challenge, ch.bits)
    expect(pow.extractPowSalt(ch.challenge)?.expiresAt).toBe(ch.expiresAt)
    expect(pow.extractPowSalt('bad')).toBeNull()
    const v = (nonce: string, sec: string, t: number, bits?: number) =>
      pow.verifyPow(ch.challenge, nonce, sec, t, bits)
    expect(await v(n, secret, now + 1000, 8)).toBe(true)
    expect(await v(n, secret, now + 1000)).toBe(false)
    expect(await v(`${n}x`, secret, now + 1000, 8)).toBe(false)
    expect(await v(n, secret, now + 200_000, 8)).toBe(false)
    expect(await v(n, 'b'.repeat(64), now + 1000, 8)).toBe(false)
  })

  it('strictly validates pool queries and rejects duplicate/excessive matches', () => {
    expect(isRateSpoofed(1_000, 0, 1e-6)).toBe(false)
    expect(isRateSpoofed(25_000, 0, 1e-3)).toBe(true)
    expect(MAX_PUBLIC_RATE).toBe(50_000_000)
    expect(proto.validatePoolQuery(SAMPLE_QUERY)).toBeNull()
    const rich = {
      max_depth: 12,
      challenges: ['on_diet', 'into_darkness'],
      floor_requirements: [
        { depth: 7, feeling: 'dark', any_rooms: ['garden'] },
      ],
      arcane_resin: 4,
      arcane_resin_filter: { uncursed: true, max_depth: 9, source: 'chest' },
      wandmaker_quest: 'rotberry',
      requirements: [
        { kind: 'weapon', effect: 'Grim', tier: { at_least: 4 } },
        { item: 'mimic_tooth', kind: 'trinket' },
      ],
    }
    expect(proto.validatePoolQuery(JSON.stringify(rich))).toBeNull()
    const tooMany = Array.from({ length: 20 }, () => ({
      any_of: [{ item: 'a' }, { item: 'b' }, { item: 'c' }, { item: 'd' }],
    }))
    const badObjs: unknown[] = [
      { max_depth: 5 },
      { max_depth: 5, requirements: [] },
      { max_depth: 25, requirements: [{ item: 'sword' }] },
      { requirements: [{}] },
      { evil: 1, requirements: [{ kind: 'ring' }] },
      { requirements: [{ kind: 'ring', bogus: true }] },
      { requirements: [{ uncursed: true }] },
      { requirements: [{ kind: 'trinket' }] },
      { requirements: [{ kind: 'artifact' }] },
      { requirements: [{ kind: 'ring', blanket: true }] },
      {
        floor_requirements: [{ depth: 5, feeling: 'dark' }],
        requirements: [{ kind: 'ring' }],
      },
      { arcane_resin: -1, requirements: [{ kind: 'ring' }] },
      { wandmaker_quest: 'nope', requirements: [{ kind: 'ring' }] },
      { requirements: tooMany },
    ]
    expect(proto.validatePoolQuery('not json')).not.toBeNull()
    for (const o of badObjs)
      expect(proto.validatePoolQuery(JSON.stringify(o))).not.toBeNull()
    const base = {
      type: 'done',
      jobId: 'j1',
      leaseId: 1,
      from: 0,
      to: 500,
      elapsedMs: 1000,
    }
    const dup = [seedItem(5), seedItem(5)]
    expect(proto.validPoolDone({ ...base, matches: dup })).toBeNull()
    const over = Array.from({ length: 257 }, (_, i) => seedItem(i))
    expect(proto.validPoolDone({ ...base, matches: over })).toBeNull()
  })
})

describe('PoolHub always-on volunteer pool', () => {
  it('runs PoW submit, exact canary, 1x serialization, zero hot-path writes & withdraw', async () => {
    const sockets = installSockets()
    try {
      const { env, pool, poolState, lobbyState } = h.makeWorkerHarness()
      const { ch, nonce } = await solveChallenge(env)
      expect(typeof poolState.storage.data.get('pow_secret')).toBe('string')
      const volWs = await sockets.open(env)
      await send(pool, volWs, volHello(4, 'c'.repeat(64)))
      expect(volWs.events()[0].type).toBe('welcome')
      expect(volWs.events()[1].type).toBe('idle')

      const sWs = await sockets.open(env)
      const putsBefore = poolState.storage.puts
      await send(pool, sWs, submitMsg(ch.challenge, nonce, 1000))
      const jobId = sWs.events()[0].jobId as string
      expect(sWs.events()[0].type).toBe('accepted')
      const putsAfter = poolState.storage.puts
      expect(putsAfter - putsBefore).toBe(2)
      expect(poolState.storage.data.has(`job:${jobId}`)).toBe(true)

      const canary = volWs.events()[2]
      expect(canary.jobId).not.toBe(proto.CANARY_JOB_ID)
      expect(canary.jobId).toMatch(/^[0-9a-f]{16}$/)
      const c = canaryOf(canary.queryJson)

      let serials = 0
      const orig = volWs.serializeAttachment.bind(volWs)
      volWs.serializeAttachment = (v: unknown) => {
        serials++
        orig(v)
      }
      await send(pool, volWs, doneMsg(canary, 25, [c.expectedSeed]))
      expect(serials).toBe(1)
      const pkt1 = volWs.events()[3]
      expect(pkt1.jobId).toBe(jobId)
      expect(pkt1.queryJson).toBe(SAMPLE_QUERY)

      serials = 0
      backdate(pool, volWs, 1_200)
      await send(pool, volWs, doneMsg(pkt1, 1200, [pkt1.startSeed + 1]))
      expect(serials).toBe(1)
      expect(sWs.events()[1].matches).toHaveLength(1)
      expect(volWs.events()[4].queryJson).toBeUndefined()
      expect(poolState.storage.puts).toBe(putsAfter)

      await pool.webSocketMessage(volWs, 'ping')
      expect(volWs.events()[5]).toBe('pong')
      await send(pool, sWs, { type: 'withdraw', jobId })
      expect(sWs.closed?.code).toBe(1000)
      expect(volWs.events()[6]).toEqual({ type: 'cancel', jobId })
      expect(lobbyState.storage.puts).toBeGreaterThan(0)
      expect(poolState.storage.alarmAt).toBeNull()
    } finally {
      sockets.restore()
    }
  }, 15_000)

  it('quarantines wildcard canaries and uses graduated 2-searcher reject + persistence', async () => {
    const sockets = installSockets()
    try {
      const { env, pool, poolState } = h.makeWorkerHarness()
      const submitJob = async (ip: string) => {
        const ws = await sockets.open(env, ip)
        const { ch, nonce } = await solveChallenge(env)
        await send(pool, ws, submitMsg(ch.challenge, nonce))
        return ws
      }
      const s1 = await submitJob('198.51.100.1')
      const s2 = await submitJob('198.51.100.2')

      const wild = await sockets.open(env, '198.51.100.9')
      await send(pool, wild, volHello())
      const wc = wild.events()[1]
      const all64 = Array.from({ length: 64 }, (_, i) => wc.startSeed + i)
      await send(pool, wild, doneMsg(wc, 10, all64))
      expect(wild.closed?.code).toBe(4003)

      const vol = await sockets.open(env, '198.51.100.10')
      const hello = volHello(2, 'd'.repeat(64))
      await send(pool, vol, hello)
      const rej = (b: { jobId: string; leaseId: number }) => ({
        type: 'reject',
        jobId: b.jobId,
        leaseId: b.leaseId,
      })
      const c1 = vol.events()[1]
      const c1Seed = canaryOf(c1.queryJson).expectedSeed
      await send(pool, vol, doneMsg(c1, 10, [c1Seed]))
      const p1 = vol.events()[2]
      backdate(pool, vol, 1_000)
      await send(pool, vol, doneMsg(p1, 1000, [p1.startSeed]))
      const firstS = p1.jobId === s1.events()[0].jobId ? s1 : s2
      const secondS = firstS === s1 ? s2 : s1
      const b1 = firstS.events()[1]
      expect(pool.credits.size).toBe(1)

      await send(pool, firstS, rej(b1))
      expect(vol.closed).toBeUndefined()
      expect(pool.volunteers.get(vol)?.forceCanary).toBe(true)
      expect(pool.credits.size).toBe(0)
      expect(pool.scheduler.jobs.get(b1.jobId)?.tested).toBe(0)

      const p2 = vol.events()[3]
      backdate(pool, vol, 1_000)
      await send(pool, vol, doneMsg(p2, 1000, [p2.startSeed]))
      const nextQ = vol.events()[4].queryJson
      expect(CANARY_CASES.some((x) => x.queryJson === nextQ)).toBe(true)

      await send(pool, secondS, rej(secondS.events()[1]))
      expect(vol.closed?.code).toBe(4003)
      expect(pool.credits.size).toBe(0)

      const woken = new PoolHub(poolState, env)
      const recon = await sockets.open(env, '198.51.100.10')
      await woken.webSocketMessage(recon, JSON.stringify(hello))
      expect(recon.closed?.code).toBe(4003)
    } finally {
      sockets.restore()
    }
  }, 15_000)
})
