import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import { SHPD_VERSION } from '../../../src/engine/constants'
import { Meter } from '../../../src/features/environments/activity'
import * as pow from '../../../src/features/environments/pool-pow'
import { POOL_VERSION } from '../../../src/features/environments/pool-protocol'
import { claimHost, VERSION } from '../../../src/features/environments/protocol'
import worker, {
  ClusterLobby,
  ClusterRoom,
  PoolHub,
} from '../../../worker/index'
import type { VolunteerAttachment } from '../../../worker/pool-state'
import * as h from './worker-harness'

// Cloudflare drops a Durable Object's memory after ten idle seconds. Each test
// rebuilds the object between events, as a quiet pool or room does for real.
const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
const savedPair = globalThis.WebSocketPair
const queryJson = '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}'
let now = 1_750_000_000_000
let spies: Array<{ mockRestore(): void }> = []
beforeEach(() => {
  now = 1_750_000_000_000
  spies = [
    spyOn(Date, 'now').mockImplementation(() => now),
    spyOn(pow, 'verifyPow').mockResolvedValue(true),
  ]
})
afterEach(() => {
  for (const spy of spies) spy.mockRestore()
  sockets.restore()
  globalThis.WebSocketPair = savedPair
})

async function quietPool() {
  const { env, pool, poolState } = h.makeWorkerHarness()
  let hub: PoolHub = pool
  const wake = () => {
    hub = new PoolHub(poolState, env)
    return hub
  }
  const send = (ws: h.FakeCfSocket, data: object) =>
    hub.webSocketMessage(ws, JSON.stringify(data))
  const { challenge } = await pow.createChallenge(await pool.getPowSecret())
  const searcher = await sockets.open(env, '192.0.2.10')
  const hello = { version: POOL_VERSION, engine: h.WASM_HASH }
  await send(searcher, {
    ...hello,
    type: 'submit',
    queryJson,
    startSeed: 0,
    probability: 1e-10,
    challenge,
    nonce: 'test',
  })
  const ws = await sockets.open(env, '192.0.2.20')
  await send(ws, {
    ...hello,
    type: 'volunteer',
    cores: 2,
    proof: 'd'.repeat(64),
  })
  /** Finishes the current packet on a freshly woken hub. */
  const finish = async () => {
    const { lease } = ws.deserializeAttachment() as VolunteerAttachment
    if (!lease) throw new Error('Missing lease')
    now += 30_000
    wake()
    await send(ws, {
      type: 'done',
      jobId: lease.jobId,
      leaseId: lease.leaseId,
      from: lease.startSeed,
      to: lease.endSeedExclusive,
      elapsedMs: 30_000,
      matches: lease.canary
        ? [
            {
              value: lease.expectedSeed,
              code: lease.expectedCode,
              selectedTrinket: null,
            },
          ]
        : [],
    })
    return lease
  }
  await finish()
  return { poolState, ws, finish, wake }
}

const total = (hub: PoolHub) =>
  [...hub.credits.values()].reduce((sum, n) => sum + n, 0)

it('never repeats a range or loses credit when the pool sleeps between packets', async () => {
  const { poolState, finish, wake } = await quietPool()
  const starts = new Set<number>()
  let tested = 0
  let puts = 0
  // The next hidden test packet comes at random, after eight packets or more.
  for (let i = 0; i < 8; i++) {
    // The spent proof expires after two minutes, which saves once.
    if (i === 4) puts = poolState.storage.puts
    const lease = await finish()
    expect(lease.canary).toBeUndefined()
    starts.add(lease.startSeed)
    tested += lease.endSeedExclusive - lease.startSeed
  }
  expect(starts.size).toBe(8)
  // After that, packets and wakes cost no row writes.
  expect(poolState.storage.puts).toBe(puts)
  const hub = wake()
  await hub.alarm()
  expect(total(hub)).toBe(tested)
  expect([...hub.scheduler.jobs.values()][0]?.completedPackets).toBe(8)
})

it('keeps the credit and lease of a volunteer whose close wakes the pool', async () => {
  const { ws, finish, wake } = await quietPool()
  const done = await finish()
  const { lease } = ws.deserializeAttachment() as VolunteerAttachment
  ws.close()
  const hub = wake()
  await hub.webSocketClose(ws)
  await hub.webSocketError(ws)
  const tested = done.endSeedExclusive - done.startSeed
  expect(total(hub)).toBe(tested)
  const woken = wake()
  await woken.alarm()
  expect(total(woken)).toBe(tested)
  expect([...woken.scheduler.jobs.values()][0]?.reissue).toEqual([
    {
      startSeed: lease?.startSeed ?? -1,
      endSeedExclusive: lease?.endSeedExclusive ?? -1,
    },
  ])
})

it('credits each chunk once when a room sleeps between reports', async () => {
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
  } as unknown as typeof WebSocketPair
  const { env } = h.makeWorkerHarness()
  const state = new h.FakeState()
  let room = new ClusterRoom(state, env)
  const fetchRoom = (path: string, init?: RequestInit) =>
    room.fetch(new Request(`https://room.internal${path}`, init))
  const res = await fetchRoom('/init', {
    method: 'POST',
    body: JSON.stringify({
      room: 'c'.repeat(24),
      engine: h.WASM_HASH,
      nativeEngine: h.NATIVE_ENGINE,
    }),
  })
  const { token } = (await res.json()) as { token: string }
  const send = (ws: h.FakeCfSocket, msg: object) =>
    room.webSocketMessage(ws, JSON.stringify(msg))
  const connect = async (creds: object, ip: string) => {
    await fetchRoom('/socket', { headers: { 'x-client-hash': ip } })
    const ws = state.sockets.at(-1) as h.FakeCfSocket
    const hello = { type: 'hello', version: VERSION, engine: h.WASM_HASH }
    await send(ws, { ...hello, ...creds })
    return ws
  }
  const host = await connect(claimHost(token), '0'.repeat(16))
  const open = { type: 'community', enabled: true, listed: true }
  await send(host, { ...open, searching: true, title: 'Test' })
  const helper = await connect(
    {
      role: 'join',
      token: host.events().at(-1).invite.token,
      proof: 'd'.repeat(64),
      device: { kind: 'browser', name: 'Helper', capacity: 1 },
    },
    '2'.repeat(16)
  )
  const { id } = helper.events()[0].peer
  const puts = state.storage.puts
  const wake = () => {
    room = new ClusterRoom(state, env)
  }
  for (let i = 0; i < 5; i++) {
    const range = { startSeed: i * 1_000, endSeedExclusive: (i + 1) * 1_000 }
    wake()
    await send(host, {
      type: 'send',
      id,
      command: { type: 'scan', job: -i - 1, slot: 0, queryJson, range },
    })
    now += 11_000
    wake()
    await send(helper, {
      type: 'progress',
      job: -i - 1,
      from: range.startSeed,
      to: range.endSeedExclusive,
      matches: [],
    })
  }
  expect(state.storage.puts).toBe(puts)
  // Writing the room moves the credit to storage. Waking must not add both.
  const credits = () =>
    (
      state.storage.data.get('room') as {
        hub: { activity: { credits: Array<[string, number]> } }
      }
    ).hub.activity.credits.map(([, n]) => n)
  for (let i = 0; i < 2; i++) {
    wake()
    await send(host, { type: 'configure', id, name: `Helper ${i}` })
    expect(credits()).toEqual([5_000])
  }
})

it('saves every graph minute and never recounts tables after waking', async () => {
  const state = new h.FakeState()
  const queries: string[] = []
  const { exec } = state.storage.sql
  state.storage.sql.exec = (query, ...params) => {
    queries.push(query)
    return exec(query, ...params)
  }
  const visit = (i: number) =>
    new ClusterLobby(state).fetch(
      h.makeRequest('https://lobby.internal/upsert', {
        method: 'POST',
        body: JSON.stringify({
          room: 'a'.repeat(24),
          title: 'Ring hunt',
          joinToken: 'b'.repeat(32),
          helpers: 1,
          searching: true,
          shpdVersion: SHPD_VERSION,
          credits: [{ id: 'f'.repeat(16), tested: 1_000 }],
          summary: {
            run: 'a'.repeat(36),
            target: 'Ring',
            phase: 'searching',
            tested: 100_000 * (i + 1),
            rate: 500,
            matches: i + 1,
            challenges: [],
            seeds: [{ code: `AAA-AAA-AA${String.fromCharCode(65 + i)}` }],
          },
        }),
      })
    )
  await visit(0)
  queries.length = 0
  for (let i = 1; i < 10; i++) {
    now += 60_000
    await visit(i)
  }
  expect(queries.filter((q) => q.includes('COUNT('))).toEqual([])
  const view = await new ClusterLobby(state)
    .fetch(h.makeRequest('https://lobby.internal/lobby?view=community'))
    .then((r) => r.json())
  expect(view.history).toHaveLength(10)
  expect(view.finds).toHaveLength(10)
})

it('keeps a helper rate level when its slots report together every 10s', () => {
  const meter = new Meter(15_000)
  const rates: number[] = []
  for (let t = 0; t <= 120_000; t += 500) {
    if (t % 10_000 === 0)
      for (let slot = 0; slot < 8; slot++) meter.add(10_000, 0, t + slot * 50)
    const { rate } = meter.read(true, t + 400)
    if (t > 30_000) rates.push(rate)
  }
  expect(Math.min(...rates)).toBeGreaterThan(7_000)
  expect(Math.max(...rates)).toBeLessThan(9_000)
})
