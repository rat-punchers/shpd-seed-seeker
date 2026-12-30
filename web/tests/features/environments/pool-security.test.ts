import { afterEach, describe, expect, it } from 'bun:test'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import * as pow from '../../../src/features/environments/pool-pow'
import * as proto from '../../../src/features/environments/pool-protocol'
import {
  LOBBY_PATH,
  ROOMS_PATH,
} from '../../../src/features/environments/protocol'
import worker, * as idx from '../../../worker/index'
import { CANARY_CASES, seedToCode } from '../../../worker/pool-canaries'
import * as net from '../../../worker/pool-net'
import {
  INITIAL_MAX_PACKET_SEEDS,
  PoolScheduler,
} from '../../../worker/pool-scheduler'
import * as ps from '../../../worker/pool-state'
import * as h from './worker-harness'

const QUERY = JSON.stringify({
  max_depth: 5,
  requirements: [{ item: 'ring_of_wealth', upgrade: { at_least: 2 } }],
})
type Env = ReturnType<typeof h.makeWorkerHarness>['env']
const origPair = globalThis.WebSocketPair
let opened: h.FakeCfSocket[] = []
afterEach(() => {
  globalThis.WebSocketPair = origPair
  opened = []
})

async function openPool(env: Env, ip?: string) {
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
    constructor() {
      opened.push(this[1])
    }
  } as unknown as typeof WebSocketPair
  const headers: Record<string, string> = {
    origin: h.ORIGIN,
    upgrade: 'websocket',
  }
  if (ip) headers['cf-connecting-ip'] = ip
  const req = h.makeRequest(`${h.ORIGIN}/cluster/pool`, { headers })
  await worker.fetch(req, env)
  const ws = opened.at(-1)
  if (!ws) throw new Error('Missing socket')
  return ws
}
const send = (hub: idx.PoolHub, ws: h.FakeCfSocket, msg: unknown) =>
  hub.webSocketMessage(ws, JSON.stringify(msg))
const solveFrom = async (env: Env) => {
  const url = `${h.ORIGIN}/cluster/pool/challenge`
  const r = await worker.fetch(h.makeRequest(url), env)
  const ch = (await r.json()) as pow.PowChallenge
  return { ch, nonce: await pow.solvePow(ch.challenge, ch.bits) }
}
const subMsg = (challenge: string, nonce: string) => ({
  type: 'submit',
  version: proto.POOL_VERSION,
  engine: h.WASM_HASH,
  queryJson: QUERY,
  startSeed: 0,
  challenge,
  nonce,
})
const doneOf = (w: ps.PoolLease, elapsedMs: number, vals: number[] = []) => ({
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
const failMsg = (jobId: string, leaseId: number) => ({
  type: 'failed',
  jobId,
  leaseId,
})
const mkVol = (id: string, passed = 0, cores = 2): ps.VolunteerAttachment => ({
  kind: 'volunteer',
  id,
  cores,
  hasGpu: false,
  rate: passed > 0 ? 2_000 : 0,
  canariesPassed: passed,
  packetsDone: passed > 0 ? 1 : 0,
})
async function joinCanary(hub: idx.PoolHub, ws: h.FakeCfSocket, proof = '') {
  const hello = {
    type: 'volunteer',
    version: proto.POOL_VERSION,
    engine: h.WASM_HASH,
    cores: 2,
    ...(proof ? { proof } : {}),
  }
  await send(hub, ws, hello)
  const c = ws.events()[1]
  const found = CANARY_CASES.find((e) => e.queryJson === c.queryJson)
  if (!found) throw new Error('Unknown canary')
  await send(hub, ws, doneOf(c, 10, [found.expectedSeed]))
  return ws.events()[2]
}

describe('PoolScheduler wall-clock, canaries, reissue slicing & WFQ', () => {
  it('enforces randomized canaries, wallMs cap, probability immunity, reissue slicing & WFQ', () => {
    const s = new PoolScheduler()
    s.addJob('j1', 's1', QUERY, 0, 1.0, 1_000, 'ip-a')
    const vol = mkVol('v1', 0, 256)
    vol.hasGpu = true
    const run = (now: number, wallMs = 5_000) => {
      const l = s.issueLease(vol, 1, now)?.lease
      if (!l) throw new Error('Expected lease')
      const matches =
        l.expectedSeed !== undefined && l.expectedCode
          ? [{ value: l.expectedSeed, code: l.expectedCode }]
          : []
      const rep = {
        ...l,
        from: l.startSeed,
        to: l.endSeedExclusive,
        elapsedMs: 60_000,
        matches,
      }
      return { l, r: s.completeLease(vol, rep, now + wallMs) }
    }
    expect(run(2_000).l.canary).toBe(true)
    expect(vol.nextCanaryAt).toBeGreaterThanOrEqual(8)
    expect(vol.nextCanaryAt).toBeLessThanOrEqual(25)
    const first = run(10_000, 1_000)
    expect(first.l.endSeedExclusive - first.l.startSeed).toBeLessThanOrEqual(
      INITIAL_MAX_PACKET_SEEDS
    )
    expect(first.r.ok).toBe(true)
    expect(vol.quarantined).toBeUndefined()
    let sawNext = false
    for (let i = 0; i < 26 && !sawNext; i++)
      sawNext = Boolean(run(20_000 + i * 10_000, 1_000).l.canary)
    expect(sawNext).toBe(true)

    const fast = mkVol('v2', 1)
    fast.rate = 500_000
    const fl = s.issueLease(fast, 1, 500_000)?.lease
    if (!fl) throw new Error('Expected fast lease')
    const spoof = {
      ...fl,
      from: fl.startSeed,
      to: fl.endSeedExclusive,
      elapsedMs: 300_000,
      matches: [],
    }
    expect(s.completeLease(fast, spoof, 500_001).quarantine).toBe(true)
    const slow = mkVol('v3', 1)
    slow.rate = 100
    const sl = s.issueLease(slow, 1, 501_000)?.lease
    if (!sl) throw new Error('Expected slow lease')
    expect(sl.endSeedExclusive - sl.startSeed).toBeLessThan(
      fl.endSeedExclusive - fl.startSeed
    )
    expect(s.jobs.get('j1')?.reissue[0]?.startSeed).toBe(sl.endSeedExclusive)
    expect(
      s.addJob('j2', 's2', QUERY, 0, undefined, 502_000, 'ip-b')?.computeMs
    ).toBeGreaterThan(0)
  })
})

describe('PoolHub security, storage, hibernation, failed hardening & routing', () => {
  it('blocks PoW forgery/replay, hardens failed + sub-min partials & keeps KV < 2 MiB', async () => {
    const { env, pool, poolState } = h.makeWorkerHarness()
    env.POW_SECRET = 'real-private-server-secret-99999999'
    const sub = async (ch: string, n: string, ip?: string) => {
      const ws = await openPool(env, ip)
      await send(pool, ws, subMsg(ch, n))
      return ws
    }
    const forged = await pow.createChallenge(h.WASM_HASH, 16)
    expect((await sub(forged.challenge, '0')).closed?.code).toBe(4003)
    const weak = await pow.createChallenge(env.POW_SECRET, 1)
    const wn = await pow.solvePow(weak.challenge, 1)
    expect((await sub(weak.challenge, wn)).closed?.code).toBe(4003)
    const { ch, nonce } = await solveFrom(env)
    const okWs = await sub(ch.challenge, nonce, '198.51.100.1')
    expect(okWs.events()[0].type).toBe('accepted')
    expect((await sub(ch.challenge, nonce)).closed?.code).toBe(4003)

    for (let i = 0; i < 3; i++) {
      const v = await openPool(env, '198.51.100.50')
      const pw = await joinCanary(pool, v)
      await send(pool, v, failMsg(pw.jobId, 999_999))
      expect(pool.volunteers.get(v)?.lease?.leaseId).toBe(pw.leaseId)
      await send(pool, v, failMsg(pw.jobId, pw.leaseId))
    }
    expect(pool.scheduler.jobs.size).toBe(1)

    const hv = await openPool(env, '198.51.100.60')
    const hw = await joinCanary(pool, hv)
    const hl = pool.volunteers.get(hv)?.lease
    if (hl) hl.issuedAt -= 1_000
    await send(pool, hv, doneOf(hw, 1000))
    for (let i = 0; i < 3; i++) {
      const v = await openPool(env, `198.51.100.${70 + i}`)
      const pw = await joinCanary(pool, v)
      await send(pool, v, failMsg(pw.jobId, pw.leaseId))
    }
    expect(pool.scheduler.jobs.size).toBe(1)

    const spam = await openPool(env, '198.51.100.80')
    let sw = await joinCanary(pool, spam)
    for (let i = 0; i <= 10 && !spam.closed; i++) {
      const bad = { ...doneOf(sw, 600), to: sw.startSeed + 10 }
      await send(pool, spam, bad)
      sw = spam.events().at(-1)
    }
    expect(spam.closed?.code).toBe(4003)

    const bigQ = `${' '.repeat(50_000)}${QUERY}`
    const now = Date.now()
    for (let i = 0; i < 35; i++)
      pool.scheduler.addJob(`big-${i}`, `s-${i}`, bigQ, i, undefined, now)
    await pool.persistJobs()
    for (const [k, v] of poolState.storage.data) {
      const sz = Buffer.byteLength(JSON.stringify(v), 'utf8')
      expect(sz).toBeLessThan(2 * 1024 * 1024)
      if (k.startsWith('job:')) expect(sz).toBeLessThan(100_000)
    }
  }, 15_000)

  it('persists receipts, stops credit replay, expires 2h jobs & enforces net/rate/headers', async () => {
    idx.resetRateLimiter()
    const { env, pool, poolState, lobbyState } = h.makeWorkerHarness()
    const sWs = await openPool(env, '203.0.113.1')
    const { ch, nonce } = await solveFrom(env)
    await send(pool, sWs, subMsg(ch.challenge, nonce))
    const vol = await openPool(env, '203.0.113.2')
    const w = await joinCanary(pool, vol, 'e'.repeat(64))
    const vl = pool.volunteers.get(vol)?.lease
    if (vl) vl.issuedAt -= 1_000
    await send(pool, vol, doneOf(w, 1000, [w.startSeed]))
    await pool.persistJobs()

    const woken = new idx.PoolHub(poolState, env)
    await send(woken, sWs, {
      type: 'reject',
      jobId: w.jobId,
      leaseId: w.leaseId,
    })
    const job = woken.scheduler.jobs.get(w.jobId)
    expect(job?.matchesFound).toBe(0)
    if (job) job.createdAt = Date.now() - ps.MAX_JOB_TTL_MS - 1_000
    woken.credits.set('alice', 500)
    await woken.alarm()
    expect(woken.scheduler.jobs.size).toBe(0)
    expect(sWs.closed?.code).toBe(4003)
    const putsAfter = lobbyState.storage.puts
    await new idx.PoolHub(poolState, env).alarm()
    expect(lobbyState.storage.puts).toBe(putsAfter)

    const raw = h.makeRequest(`${h.ORIGIN}/cluster/pool`, {
      headers: { 'x-client-hash': 'deadbeefdeadbeef' },
    })
    const stripped = net.withClientHash(raw, undefined).headers
    expect(stripped.get('x-client-hash')).toBeNull()
    expect(net.normalizeClientIp('2001:db8:85a3::1')).toBe(
      net.normalizeClientIp('2001:0db8:85a3:0000:ffff::99')
    )
    expect(net.normalizeClientIp('::ffff:203.0.113.5')).toBe('203.0.113.5')
    for (let i = 0; i < net.MAX_RATE_BUCKETS + 100; i++)
      net.allowRate('flood', `h${i}`, 10)
    expect(net.rateBucketCount()).toBeLessThanOrEqual(net.MAX_RATE_BUCKETS)
    idx.resetRateLimiter()

    const hit = async (path: string, ip: string, method = 'GET', x = {}) => {
      const headers = { 'cf-connecting-ip': ip, ...x }
      const req = h.makeRequest(`${h.ORIGIN}${path}`, { method, headers })
      return (await idx.handleWorkerRequest(req, env)).status
    }
    for (let i = 0; i < 30; i++)
      expect(await hit(proto.POOL_CHALLENGE_PATH, '2001:db8:1::1')).toBe(200)
    expect(await hit(proto.POOL_CHALLENGE_PATH, '2001:db8:1::9999')).toBe(429)
    for (let i = 0; i < 120; i++)
      expect(await hit(LOBBY_PATH, '2001:db8:1::1')).toBe(200)
    expect(await hit(LOBBY_PATH, '2001:db8:1::1')).toBe(429)
    const rHdr = { origin: h.ORIGIN, 'sec-fetch-site': 'same-origin' }
    for (let i = 0; i < 12; i++)
      expect(await hit(ROOMS_PATH, '203.0.113.5', 'POST', rHdr)).toBe(200)
    expect(await hit(ROOMS_PATH, '::ffff:203.0.113.5', 'POST', rHdr)).toBe(429)

    const p = join(import.meta.dir, '../../../public/_headers')
    const hdrs = readFileSync(p, 'utf8')
    expect(hdrs).toContain('/join\n  Referrer-Policy: no-referrer')
    expect(hdrs).toContain('/join/*\n  Referrer-Policy: no-referrer')
  }, 15_000)
})
