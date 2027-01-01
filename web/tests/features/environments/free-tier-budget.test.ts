import { afterEach, expect, it, spyOn } from 'bun:test'
import { SHPD_VERSION } from '../../../src/engine/constants'
import { Meter } from '../../../src/features/environments/activity'
import { parseCommunitySnapshot } from '../../../src/features/environments/community-snapshot'
import * as pow from '../../../src/features/environments/pool-pow'
import { POOL_VERSION } from '../../../src/features/environments/pool-protocol'
import { claimHost, VERSION } from '../../../src/features/environments/protocol'
import {
  CLOUD_CHUNK_MS,
  LOCAL_CHUNK_MS,
  MAX_REMOTE_CHUNK,
  MAX_REMOTE_GROWTH,
  nextSize,
} from '../../../src/features/environments/ranges'
import worker, { ClusterLobby, ClusterRoom } from '../../../worker/index'
import { LOBBY_PERSIST_MS } from '../../../worker/lobby'
import { JOB_PERSIST_MS } from '../../../worker/pool'
import { CREDIT_FLUSH_MS, SUMMARY_THROTTLE_MS } from '../../../worker/room-sync'
import * as h from './worker-harness'

const sockets = h.createPoolSocketHelper((req, env) => worker.fetch(req, env))
const origWs = globalThis.WebSocketPair
let clock: ReturnType<typeof spyOn> | undefined
let verify: ReturnType<typeof spyOn> | undefined

afterEach(() => {
  clock?.mockRestore()
  clock = undefined
  verify?.mockRestore()
  verify = undefined
  sockets.restore()
  globalThis.WebSocketPair = origWs
})

const makeSummary = (run: string, tested: number, rate: number) => ({
  run,
  target: 'Ring',
  phase: 'searching' as const,
  tested,
  rate,
  matches: 0,
  challenges: [],
  seeds: [],
})

it('coalesces ClusterLobby summary heartbeats and keeps credit caps out of SQLite', async () => {
  let now = 1_750_000_000_000
  clock = spyOn(Date, 'now').mockImplementation(() => now)
  const state = new h.FakeState()
  const lobby = new ClusterLobby(state)
  const post = (body: object) =>
    lobby.fetch(
      h.makeRequest('https://lobby.internal/upsert', {
        method: 'POST',
        body: JSON.stringify(body),
      })
    )
  const run = 'a'.repeat(36)
  const base = {
    room: 'a'.repeat(24),
    title: 'Ring hunt',
    joinToken: 'b'.repeat(32),
    helpers: 1,
    searching: true,
    shpdVersion: SHPD_VERSION,
    ownerHash: '1'.repeat(16),
    summary: makeSummary(run, 1_000, 500),
  }
  await post(base)
  const afterCreate = state.storage.puts
  expect(afterCreate).toBeGreaterThan(0)
  for (let i = 1; i <= 5; i++) {
    now += 15_000
    await post({
      ...base,
      summary: makeSummary(run, 1_000 + i * 500, 500 + i),
    })
  }
  // One save for the new minute on the speed graph, not one per heartbeat.
  expect(state.storage.puts).toBe(afterCreate + 1)
  now += LOBBY_PERSIST_MS
  await post({ ...base, summary: makeSummary(run, 9_000, 600) })
  expect(state.storage.puts).toBe(afterCreate + 2)

  const tables = state.storage.sql
    .exec<{ name: string }>(
      "SELECT name FROM sqlite_master WHERE type = 'table'"
    )
    .toArray()
    .map((r) => r.name)
  expect(tables).not.toContain('community_credit_window')

  const id = 'f'.repeat(16)
  await post({ ...base, credits: [{ id, tested: 75_000_000 }] })
  const woken = new ClusterLobby(state)
  await woken.fetch(
    h.makeRequest('https://lobby.internal/upsert', {
      method: 'POST',
      body: JSON.stringify({ ...base, credits: [{ id, tested: 5_000_000 }] }),
    })
  )
  const view = await woken
    .fetch(h.makeRequest('https://lobby.internal/lobby?view=community'))
    .then((r) => r.json())
  expect(view.leaders).toEqual([{ id, tested: 75_000_000 }])
})

it('decouples ClusterRoom credit flushes to CREDIT_FLUSH_MS and skips puts on summary syncs', async () => {
  let now = 1_750_000_000_000
  clock = spyOn(Date, 'now').mockImplementation(() => now)
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
  } as unknown as typeof WebSocketPair
  const { env, lobby } = h.makeWorkerHarness()
  const state = new h.FakeState()
  let room = new ClusterRoom(state, env)
  const roomReq = (path: string, init?: RequestInit) =>
    room.fetch(new Request(`https://room.internal${path}`, init))
  const init = await roomReq('/init', {
    method: 'POST',
    body: JSON.stringify({
      room: 'c'.repeat(24),
      engine: h.WASM_HASH,
      nativeEngine: h.NATIVE_ENGINE,
    }),
  })
  const { token } = (await init.json()) as { token: string }
  const send = (ws: h.FakeCfSocket, msg: object) =>
    room.webSocketMessage(ws, JSON.stringify(msg))
  const connect = async (creds: object, ip: string) => {
    await roomReq('/socket', { headers: { 'x-client-hash': ip } })
    const ws = state.sockets.at(-1) as h.FakeCfSocket
    await send(ws, {
      type: 'hello',
      version: VERSION,
      engine: h.WASM_HASH,
      ...creds,
    })
    return ws
  }
  const community = (tested = 0, rate = 0) => ({
    type: 'community',
    enabled: true,
    listed: true,
    searching: true,
    title: 'Test',
    ...(tested ? { summary: makeSummary('b'.repeat(36), tested, rate) } : {}),
  })
  const host = await connect(claimHost(token), '0'.repeat(16))
  await send(host, community())
  const invite = host.events().at(-1).invite.token as string
  const helper = await connect(
    {
      role: 'join',
      token: invite,
      proof: 'd'.repeat(64),
      device: { kind: 'browser', name: 'Helper', capacity: 8 },
    },
    '2'.repeat(16)
  )
  const peerId = helper.events()[0].peer.id as string
  await send(host, {
    type: 'send',
    id: peerId,
    command: {
      type: 'scan',
      job: -1,
      slot: 0,
      queryJson: '{"requirements":[{"kind":"ring"}]}',
      range: { startSeed: 0, endSeedExclusive: 1000 },
    },
  })
  const prog = (from: number, to: number) =>
    send(helper, { type: 'progress', job: -1, from, to, matches: [] })
  now += 1_000
  await prog(0, 100)
  now += SUMMARY_THROTTLE_MS
  await send(host, community(100, 100))
  const leaders = async () =>
    (
      await lobby
        .fetch(h.makeRequest('https://lobby.internal/lobby?view=community'))
        .then((r) => r.json())
    ).leaders as Array<{ tested: number }>
  expect((await leaders())[0]?.tested).toBe(100)

  room = new ClusterRoom(state, env)
  const putsBefore = state.storage.puts
  now += 1_000
  await prog(100, 250)
  now += SUMMARY_THROTTLE_MS
  await send(host, community(250, 150))
  expect(state.storage.puts).toBe(putsBefore)
  expect((await leaders())[0]?.tested).toBe(100)

  now += CREDIT_FLUSH_MS
  await send(host, community(250, 150))
  expect((await leaders())[0]?.tested).toBe(250)
})

it('skips PoolHub storage puts on transient alarms before JOB_PERSIST_MS', async () => {
  let now = 1_750_000_000_000
  clock = spyOn(Date, 'now').mockImplementation(() => now)
  verify = spyOn(pow, 'verifyPow').mockResolvedValue(true)
  const { env, pool, poolState } = h.makeWorkerHarness()
  const { challenge } = await pow.createChallenge(await pool.getPowSecret())
  const ws = await sockets.open(env, '192.0.2.10')
  await pool.webSocketMessage(
    ws,
    JSON.stringify({
      type: 'submit',
      version: POOL_VERSION,
      engine: h.WASM_HASH,
      queryJson: '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}',
      startSeed: 0,
      probability: 1e-10,
      challenge,
      nonce: 'test',
    })
  )
  const jobId = ws.events()[0].jobId as string
  const job = pool.scheduler.jobs.get(jobId)
  if (!job) throw new Error('Missing job')
  const putsAfterSubmit = poolState.storage.puts
  job.tested += 500
  // Transient alarm (< JOB_PERSIST_MS) should not write jobs to storage.
  now += 5_000
  await pool.alarm()
  expect(poolState.storage.puts).toBe(putsAfterSubmit)
  // Alarm at JOB_PERSIST_MS checkpoints dirty job state once.
  now += JOB_PERSIST_MS
  await pool.alarm()
  expect(poolState.storage.puts).toBeGreaterThan(putsAfterSubmit)
  expect(poolState.storage.data.get(`job:${jobId}`)).toMatchObject({
    tested: 500,
  })
})

it('embeds pool status in /cluster/lobby?view=community and omits it on paged requests', async () => {
  const { env } = h.makeWorkerHarness()
  const first = await worker.fetch(
    h.makeRequest(`${h.ORIGIN}/cluster/lobby?view=community`),
    env
  )
  expect(first.headers.get('Cache-Control')).toBe('public, max-age=30')
  const body = await first.json()
  const snap = parseCommunitySnapshot(body)
  expect(snap.pool).toEqual({
    volunteers: 0,
    activeHelpers: 0,
    searches: 0,
    rate: 0,
    packetMs: 30_000,
  })
  const paged = await worker.fetch(
    h.makeRequest(`${h.ORIGIN}/cluster/lobby?view=community&before=100`),
    env
  )
  expect((await paged.json()).pool).toBeUndefined()
})

it('targets 10s chunks with 4x growth cap for cloud peers and keeps Meter active across 10s cadence', () => {
  // Fast remote cloud peer grows at most 4x per step up to MAX_REMOTE_CHUNK.
  const lease = (size: number) => ({
    id: 'p1',
    job: 1,
    slot: 0,
    range: { startSeed: 0, endSeedExclusive: size },
    cursor: size,
    issuedAt: 0,
    startedAt: 0,
    lastProgress: 0,
  })
  expect(nextSize(lease(65_536), 500, MAX_REMOTE_CHUNK, CLOUD_CHUNK_MS)).toBe(
    65_536 * MAX_REMOTE_GROWTH
  )
  // Steady 10k seeds/sec remote cloud peer targets 10s (100k seeds, capped at 4x).
  expect(nextSize(lease(20_000), 2_000, MAX_REMOTE_CHUNK, CLOUD_CHUNK_MS)).toBe(
    20_000 * MAX_REMOTE_GROWTH
  )
  // Local/LAN peer stays at 2s target.
  expect(nextSize(lease(20_000), 2_000, MAX_REMOTE_CHUNK, LOCAL_CHUNK_MS)).toBe(
    20_000
  )
  // 15s Meter stays non-zero across 10s cloud report intervals.
  const meter = new Meter(15_000)
  meter.add(0, 0, 0)
  meter.add(100_000, 0, 10_000)
  expect(meter.read(true, 12_000).rate).toBeGreaterThan(0)
  expect(meter.read(true, 26_000).rate).toBe(0)
})
