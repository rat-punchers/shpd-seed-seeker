import { afterEach, describe, expect, it, spyOn } from 'bun:test'
import * as pow from '../../../src/features/environments/pool-pow'
import * as proto from '../../../src/features/environments/pool-protocol'
import worker, { PoolHub } from '../../../worker/index'
import { CANARY_CASES, seedToCode } from '../../../worker/pool-canaries'
import { pickEmptyAudit } from '../../../worker/pool-spotcheck'
import type { PoolLease } from '../../../worker/pool-state'
import * as h from './worker-harness'

const QUERY = JSON.stringify({
  max_depth: 5,
  requirements: [{ item: 'ring_of_wealth', upgrade: { at_least: 2 } }],
})
type Env = ReturnType<typeof h.makeWorkerHarness>['env']
const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
let verifySpy: ReturnType<typeof spyOn> | undefined
afterEach(() => {
  verifySpy?.mockRestore()
  verifySpy = undefined
  sockets.restore()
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
    probability: 1e-9,
    startSeed: 0,
    challenge: ch.challenge,
    nonce: 'test-nonce',
  })
  return { ws, jobId: ws.events()[0].jobId as string }
}
async function joinVol(pool: PoolHub, env: Env, ip: string, proofHex: string) {
  const ws = await sockets.open(env, ip)
  await send(pool, ws, {
    type: 'volunteer',
    version: proto.POOL_VERSION,
    engine: h.WASM_HASH,
    cores: 2,
    proof: proofHex,
  })
  return ws
}
async function passFirstCanary(pool: PoolHub, ws: h.FakeCfSocket) {
  const c = ws.events()[1] as PoolLease & { queryJson: string }
  const found = CANARY_CASES.find((e) => e.queryJson === c.queryJson)
  if (!found) throw new Error('Expected synthetic canary')
  await send(pool, ws, doneMsg(c, 15, [found.expectedSeed]))
  return ws.events()[2] as PoolLease & { queryJson?: string }
}

describe('PoolHub real-job spot-checks, 2-of-3 tie-breakers & anti-self-dealing', () => {
  it('catches silent-droppers via indistinguishable real-job spot-checks and 2-of-3 tie-breaking', async () => {
    const { env, pool, poolState } = h.makeWorkerHarness()
    const { ws: sWs, jobId } = await submitJob(pool, env, '198.51.100.1')

    // Honest Volunteer A passes initial canary and finds a real match seed.
    const volA = await joinVol(pool, env, '198.51.100.10', 'a'.repeat(64))
    const pA = await passFirstCanary(pool, volA)
    const matchSeed = pA.startSeed + 7
    backdate(pool, volA)
    await send(pool, volA, doneMsg(pA, 1000, [matchSeed]))
    expect(sWs.events()).toHaveLength(2)
    expect(pool.scheduler.jobs.get(jobId)?.spotChecks).toHaveLength(1)

    // Silent-dropper Volunteer B gets a normal-sized real-job spot-check (same jobId, >64 seeds).
    const volB = await joinVol(pool, env, '198.51.100.11', 'b'.repeat(64))
    const pB = volB.events()[1] as PoolLease & { queryJson?: string }
    expect(pB.jobId).toBe(jobId)
    expect(pB.endSeedExclusive - pB.startSeed).toBeGreaterThan(64)
    expect(matchSeed).toBeGreaterThanOrEqual(pB.startSeed)
    expect(matchSeed).toBeLessThan(pB.endSeedExclusive)

    // B silently returns [] -> NOT banned yet (1v1 anti-framing), credit withheld, dispute opened.
    backdate(pool, volB)
    await send(pool, volB, doneMsg(pB, 1000, []))
    expect(volB.closed).toBeUndefined()
    const bContrib = pool.volunteers.get(volB)?.contributor ?? ''
    expect(pool.credits.get(bContrib)).toBeUndefined()
    expect(pool.scheduler.jobs.get(jobId)?.spotChecks[0]?.dispute).toBeDefined()

    // Volunteer C gets the tie-breaker and confirms matchSeed -> B quarantined (4003), no duplicate batch.
    const volC = await joinVol(pool, env, '198.51.100.12', 'c'.repeat(64))
    const pC = volC.events()[1] as PoolLease
    expect(pC.jobId).toBe(jobId)
    backdate(pool, volC)
    await send(pool, volC, doneMsg(pC, 1000, [matchSeed]))
    expect(volB.closed?.code).toBe(4003)
    expect(sWs.events()).toHaveLength(2)
    expect(
      pool.scheduler.jobs.get(jobId)?.spotChecks[0]?.confirmers
    ).toHaveLength(2)

    // Reconnect from quarantined B's IP/contributor is rejected even after DO wake-up.
    const woken = new PoolHub(poolState, env)
    const reconB = await sockets.open(env, '198.51.100.11')
    await woken.webSocketMessage(
      reconB,
      JSON.stringify({
        type: 'volunteer',
        version: proto.POOL_VERSION,
        engine: h.WASM_HASH,
        cores: 2,
        proof: 'b'.repeat(64),
      })
    )
    expect(reconB.closed?.code).toBe(4003)

    // Once confirmers >= 2, a 4th silent-dropper D is quarantined immediately on 1st omission.
    const volD = await joinVol(pool, env, '198.51.100.13', 'd'.repeat(64))
    const pD = volD.events()[1] as PoolLease
    backdate(pool, volD)
    await send(pool, volD, doneMsg(pD, 1000, []))
    expect(volD.closed?.code).toBe(4003)
  })

  it('prevents a colluding searcher+volunteer from framing honest volunteers', async () => {
    const { env, pool } = h.makeWorkerHarness()
    const { jobId } = await submitJob(pool, env, '203.0.113.1')

    // Colluding Volunteer A submits a fake match; malicious searcher deliberately never rejects it.
    const volA = await joinVol(pool, env, '203.0.113.10', '1'.repeat(64))
    const pA = await passFirstCanary(pool, volA)
    const fakeSeed = pA.startSeed + 3
    backdate(pool, volA)
    await send(pool, volA, doneMsg(pA, 1000, [fakeSeed]))
    const aContrib = pool.volunteers.get(volA)?.contributor ?? ''
    expect(pool.credits.get(aContrib)).toBeGreaterThan(0)

    // Honest Volunteer B scans the real range, finds nothing -> dispute opened, B stays online.
    const volB = await joinVol(pool, env, '203.0.113.11', '2'.repeat(64))
    const pB = volB.events()[1] as PoolLease
    backdate(pool, volB)
    await send(pool, volB, doneMsg(pB, 1000, []))
    expect(volB.closed).toBeUndefined()

    // Honest Volunteer C breaks the tie by also finding nothing -> Colluder A quarantined & stripped!
    const volC = await joinVol(pool, env, '203.0.113.12', '3'.repeat(64))
    const pC = volC.events()[1] as PoolLease
    backdate(pool, volC)
    await send(pool, volC, doneMsg(pC, 1000, []))
    expect(volA.closed?.code).toBe(4003)
    expect(pool.credits.get(aContrib)).toBeUndefined()
    expect(volB.closed).toBeUndefined()
    expect(volC.closed).toBeUndefined()
    expect(pool.scheduler.jobs.get(jobId)?.spotChecks).toHaveLength(0)
  })

  it('catches 0-match silent-droppers via empty-range audit, blocks same-IP credit & spares partials', async () => {
    const { env, pool } = h.makeWorkerHarness()
    const { ws: sWs, jobId } = await submitJob(pool, env, '198.51.100.55')
    const job = pool.scheduler.jobs.get(jobId)
    if (!job) throw new Error('Expected job')

    // Self-dealing volunteer from the same IP as searcher gets 0 leaderboard credit.
    const selfVol = await joinVol(pool, env, '198.51.100.55', '4'.repeat(64))
    const pSelf = await passFirstCanary(pool, selfVol)
    backdate(pool, selfVol)
    await send(pool, selfVol, doneMsg(pSelf, 1000, []))
    expect(pool.credits.size).toBe(0)
    job.recentEmpty = []

    // Silent-dropper A from another IP reports [] on a range that actually had a rare match.
    const volA = await joinVol(pool, env, '198.51.100.60', '5'.repeat(64))
    const pA = await passFirstCanary(pool, volA)
    backdate(pool, volA)
    await send(pool, volA, doneMsg(pA, 1000, []))
    expect(job.recentEmpty.length).toBeGreaterThanOrEqual(1)

    // Volunteer B audits A's empty range and discovers the hidden rare match -> searcher gets it!
    const volB = await joinVol(pool, env, '198.51.100.61', '6'.repeat(64))
    const pB = await passFirstCanary(pool, volB)
    const bAtt = pool.volunteers.get(volB)
    if (!bAtt) throw new Error('Expected volunteer B')
    const audited = pickEmptyAudit(job, bAtt, 1_000_000, true)
    if (!audited) throw new Error('Expected empty audit')
    const hiddenSeed = audited.startSeed + 5
    bAtt.lease = {
      jobId,
      leaseId: pB.leaseId,
      startSeed: audited.startSeed,
      endSeedExclusive: audited.endSeedExclusive,
      issuedAt: Date.now() - 1_000,
      expiresAt: Date.now() + 60_000,
      auditOf: audited.auditOf,
    }
    const batchesBefore = sWs.events().length
    await send(pool, volB, doneMsg(bAtt.lease, 1000, [hiddenSeed]))
    const delivered = sWs.events()[batchesBefore]
    expect(delivered.tested).toBe(0)
    expect(delivered.matches[0].value).toBe(hiddenSeed)

    // Volunteer C confirms hiddenSeed -> silent-dropper A (from audit) is quarantined (4003)!
    const volC = await joinVol(pool, env, '198.51.100.62', '7'.repeat(64))
    const pC = volC.events()[1] as PoolLease
    backdate(pool, volC)
    await send(pool, volC, doneMsg(pC, 1000, [hiddenSeed]))
    expect(volA.closed?.code).toBe(4003)

    // Legitimate partial stopping before expectedSeed stays inconclusive (no false quarantine).
    const volD = await joinVol(pool, env, '198.51.100.63', '8'.repeat(64))
    const dAtt = pool.volunteers.get(volD)
    if (!dAtt?.lease?.spotCheck) throw new Error('Expected spotCheck lease')
    const expSeed = dAtt.lease.spotCheck.expectedSeed
    dAtt.lease.startSeed = expSeed - 10_000
    dAtt.lease.endSeedExclusive = expSeed + 6_384
    dAtt.lease.issuedAt = Date.now() - 1_000
    await send(pool, volD, {
      ...doneMsg(dAtt.lease, 1000, []),
      from: dAtt.lease.startSeed,
      to: dAtt.lease.startSeed + 5_000,
    })
    expect(volD.closed).toBeUndefined()
    expect(dAtt.forceCanary).toBe(true)

    // Searcher reject purges any spot-check candidates recorded from that lease.
    const rCount = job.spotChecks.length
    expect(rCount).toBeGreaterThan(0)
    const srcLeaseId = job.spotChecks[0]?.sourceLeaseId ?? 0
    await send(pool, sWs, { type: 'reject', jobId, leaseId: srcLeaseId })
    expect(job.spotChecks.some((s) => s.sourceLeaseId === srcLeaseId)).toBe(
      false
    )
  })
})
