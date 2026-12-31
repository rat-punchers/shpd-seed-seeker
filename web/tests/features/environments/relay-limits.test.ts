import { afterEach, expect, it, spyOn } from 'bun:test'
import * as pow from '../../../src/features/environments/pool-pow'
import { POOL_VERSION } from '../../../src/features/environments/pool-protocol'
import type { PublicSearchListing } from '../../../src/features/environments/protocol'
import { PublicBoard } from '../../../worker/board'
import worker from '../../../worker/index'
import {
  FIND_WINDOW_MS,
  MAX_FIND_BUCKETS,
  recordLobbyFinds,
} from '../../../worker/lobby-helpers'
import {
  MAX_SPENT_SALTS_PER_IP,
  PoolGuards,
  seedToCode,
} from '../../../worker/pool-canaries'
import * as net from '../../../worker/pool-net'
import { PoolScheduler } from '../../../worker/pool-scheduler'
import { recordSpotCheckSeeds } from '../../../worker/pool-spotcheck'
import {
  MAX_JOBS_PER_IP,
  MAX_VOLUNTEERS_PER_IP,
  type VolunteerAttachment,
} from '../../../worker/pool-state'
import * as h from './worker-harness'

const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
afterEach(() => {
  sockets.restore()
  net.resetRateLimiter()
})

it('retires undisputed confirmations and resolves split verdicts without quarantine', () => {
  const scheduler = new PoolScheduler()
  const job = scheduler.addJob('job', 'searcher', '{}', 0, undefined, 0)
  if (!job) throw new Error('Missing job')
  const volunteer = (id: string): VolunteerAttachment => ({
    kind: 'volunteer',
    id,
    cores: 1,
    hasGpu: false,
    rate: 0,
    packetsDone: 0,
    canariesPassed: 0,
  })
  const source = volunteer('source')
  const seed = { value: 100, code: seedToCode(100) }
  const verify = (vol: VolunteerAttachment, found: boolean) => {
    const lease = scheduler.issueLease(vol, 4, 1000)?.lease
    if (!lease?.spotCheck) throw new Error('Missing spot')
    return scheduler.completeLease(
      vol,
      {
        jobId: job.jobId,
        leaseId: lease.leaseId,
        from: lease.startSeed,
        to: lease.endSeedExclusive,
        elapsedMs: 1000,
        matches: found ? [seed] : [],
      },
      2000
    )
  }
  recordSpotCheckSeeds(job, 10, source, [seed])
  expect(verify(volunteer('match'), true).quarantineAccused).toBeUndefined()
  expect(job.spotChecks).toHaveLength(0)
  recordSpotCheckSeeds(job, 11, source, [seed])
  expect(verify(volunteer('accused'), false).creditBlocked).toBe(true)
  expect(verify(volunteer('first'), true).quarantineAccused).toBeUndefined()
  const second = volunteer('second')
  const outcome = verify(second, false)
  expect(outcome.quarantineAccused).toBeUndefined()
  expect(second.quarantined).toBeUndefined()
  expect(second.forceCanary).toBe(true)
  expect(job.spotChecks).toHaveLength(0)
})

it('preserves active buckets at capacity and admits a new key only after expiry', () => {
  net.resetRateLimiter()
  const now = Date.now()
  const clock = spyOn(Date, 'now').mockReturnValue(now)
  try {
    const allow = (key: string) => net.allowRate('upgrade', key, 1)
    expect(allow('first')).toBe(true)
    clock.mockReturnValue(now + 1)
    for (let i = 1; i < net.MAX_RATE_BUCKETS; i++) allow(String(i))
    expect(net.rateBucketCount()).toBe(net.MAX_RATE_BUCKETS)
    expect(allow('new')).toBe(false)
    expect(allow('first')).toBe(false)
    clock.mockReturnValue(now + 60_000)
    expect(allow('new')).toBe(true)
    expect(allow('first')).toBe(false)
    expect(allow('1')).toBe(false)
  } finally {
    clock.mockRestore()
  }
})

for (const kind of ['room', 'owner']) {
  it(`denies new discoveries without evicting live ${kind} buckets`, () => {
    const board = new PublicBoard(new h.FakeStorage().sql)
    const remember = spyOn(board, 'remember')
    const rooms = new Map<string, number[]>()
    const owners = new Map<string, number[]>()
    const full = kind === 'room' ? rooms : owners
    const now = Date.now()
    for (let i = 0; i < MAX_FIND_BUCKETS; i++)
      full.set(String(i), [now + (i ? 1 : 0)])
    const listing: PublicSearchListing = {
      room: 'r'.repeat(24),
      joinToken: 't'.repeat(32),
      title: 'Hunt',
      updatedAt: now,
      helpers: 0,
      searching: true,
      summary: {
        run: 'a'.repeat(36),
        target: 'Ring',
        challenges: [],
        tested: 40,
        rate: 1,
        matches: 1,
        phase: 'searching',
        seeds: [{ code: 'AAA-AAA-AAA' }],
      },
    }
    const record = (time: number) =>
      recordLobbyFinds(
        board,
        rooms,
        owners,
        new Map(),
        listing,
        undefined,
        'owner',
        time
      )
    record(now + 1)
    expect(remember).not.toHaveBeenCalled()
    expect(full.has('0')).toBe(true)
    expect(rooms.has(listing.room)).toBe(false)
    expect(owners.has('owner')).toBe(false)
    record(now + FIND_WINDOW_MS)
    expect(remember).toHaveBeenCalledTimes(1)
    expect(full.has('0')).toBe(false)
    expect(full.has('1')).toBe(true)
    expect(rooms.get(listing.room)).toEqual([now + FIND_WINDOW_MS])
    expect(owners.get('owner')).toEqual([now + FIND_WINDOW_MS])
  })
}

it('buckets missing production IPs through the socket handshake and exempts local hosts', async () => {
  const { env, pool } = h.makeWorkerHarness()
  for (const host of ['localhost', '127.0.0.1', '[::1]', 'test'])
    expect(
      net.clientHashFor(h.makeRequest(`http://${host}/`), env)
    ).toBeUndefined()
  const hash = net.clientHashFor(h.makeRequest(h.ORIGIN), env)
  expect(hash).toMatch(/^[a-f0-9]{16}$/)
  const join = async (ip?: string) => {
    const ws = await sockets.open(env, ip)
    await pool.webSocketMessage(
      ws,
      JSON.stringify({
        type: 'volunteer',
        version: POOL_VERSION,
        engine: h.WASM_HASH,
        cores: 1,
      })
    )
    return ws
  }
  for (let i = 0; i < MAX_VOLUNTEERS_PER_IP; i++)
    expect(pool.volunteers.get(await join())?.clientHash).toBe(hash)
  expect((await join()).closed?.code).toBe(4003)
  expect((await join('192.0.2.122')).closed).toBeUndefined()
})

it('limits unexpired salts per network without preventing other networks from submitting', () => {
  const guards = new PoolGuards()
  for (let i = 0; i < MAX_SPENT_SALTS_PER_IP; i++)
    expect(guards.consumeSalt(String(i), 100 + i, 1, 'one')).toBe(true)
  expect(guards.consumeSalt('next', 500, 2, 'one')).toBe(false)
  expect(guards.consumeSalt('next', 500, 2, 'other')).toBe(true)
  expect(guards.consumeSalt('next', 500, 100, 'one')).toBe(false)
  expect(guards.consumeSalt('new', 500, 100, 'one')).toBe(true)
})

async function submissions() {
  const { env, pool } = h.makeWorkerHarness()
  const secret = await pool.getPowSecret()
  const challenge = async () => (await pow.createChallenge(secret)).challenge
  const submit = async (ws: h.FakeCfSocket, challenge: string) => {
    await pool.webSocketMessage(
      ws,
      JSON.stringify({
        type: 'submit',
        version: POOL_VERSION,
        engine: h.WASM_HASH,
        queryJson: '{"requirements":[{"kind":"ring"}]}',
        probability: 1e-9,
        startSeed: 0,
        challenge,
        nonce: 'test',
      })
    )
    return ws.events()[0]?.type
  }
  return { pool, env, challenge, submit }
}

it('charges the submitting socket’s network and preserves a proof denied by its cap', async () => {
  const { pool, env, challenge, submit } = await submissions()
  const ws = await sockets.open(env, '192.0.2.20')
  const { clientHash } = ws.deserializeAttachment() as { clientHash: string }
  const now = Date.now()
  for (let i = 0; i < MAX_SPENT_SALTS_PER_IP; i++) {
    const salt = i.toString(16).padStart(24, '0')
    pool.guards.consumeSalt(salt, now + pow.POW_TTL_MS, now, clientHash)
  }
  const proof = await challenge()
  const verify = spyOn(pow, 'verifyPow').mockResolvedValue(true)
  try {
    expect(await submit(ws, proof)).toBe('error')
    expect(pool.guards.spentSalts.size).toBe(MAX_SPENT_SALTS_PER_IP)
    const other = await sockets.open(env, '192.0.2.21')
    expect(await submit(other, proof)).toBe('accepted')
    expect(pool.guards.spentSalts.size).toBe(MAX_SPENT_SALTS_PER_IP + 1)
  } finally {
    verify.mockRestore()
  }
})

it('rechecks the salt and job limits when concurrent verifications finish', async () => {
  const { pool, env, challenge, submit } = await submissions()
  const verify = spyOn(pow, 'verifyPow').mockResolvedValue(true)
  try {
    const race = async (a: string, b: string) => {
      const gate = Promise.withResolvers<boolean>()
      const both = Promise.withResolvers<void>()
      let count = 0
      verify.mockImplementation(async () => {
        if (++count === 2) both.resolve()
        return gate.promise
      })
      const first = await sockets.open(env)
      const second = await sockets.open(env)
      const pending = Promise.all([submit(first, a), submit(second, b)])
      await both.promise
      gate.resolve(true)
      expect((await pending).sort()).toEqual(['accepted', 'error'])
    }
    const duplicate = await challenge()
    await race(duplicate, duplicate)
    expect(pool.guards.spentSalts.size).toBe(1)
    await race(await challenge(), await challenge())
    expect(pool.scheduler.jobs.size).toBe(MAX_JOBS_PER_IP)
    expect(pool.guards.spentSalts.size).toBe(MAX_JOBS_PER_IP)
    verify.mockResolvedValue(true)
    expect(await submit(await sockets.open(env), await challenge())).toBe(
      'error'
    )
    expect(verify).toHaveBeenCalledTimes(4)
    expect(pool.guards.spentSalts.size).toBe(MAX_JOBS_PER_IP)
  } finally {
    verify.mockRestore()
  }
})
