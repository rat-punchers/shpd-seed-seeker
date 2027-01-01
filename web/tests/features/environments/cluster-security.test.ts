import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import { Hub } from '../../../scripts/cluster/hub'
import { HOST_GRACE_MS } from '../../../scripts/cluster/hub-state'
import * as actMod from '../../../scripts/cluster/public-activity'
import { SHPD_VERSION } from '../../../src/engine/constants'
import type { SearchSummary } from '../../../src/features/environments/community'
import * as proto from '../../../src/features/environments/protocol'
import * as worker from '../../../worker/index'
import * as rh from '../../../worker/room-helpers'
import type { SocketAttachment } from '../../../worker/types'
import * as h from './worker-harness'

type H = ReturnType<typeof h.makeWorkerHarness>
type View = {
  leaders: Array<{ id: string; tested: number }>
  finds: unknown[]
  history: Array<{ rate: number }>
  searches: Array<{ room: string; helpers: number; summary?: SearchSummary }>
}
let pairs: [h.FakeCfSocket, h.FakeCfSocket][] = []
const origPair = globalThis.WebSocketPair
beforeEach(() => {
  pairs = []
  worker.resetManifestCache()
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
    constructor() {
      pairs.push([this[0], this[1]])
    }
  }
})
afterEach(() => {
  globalThis.WebSocketPair = origPair
})

const VIEW = 'https://lobby.internal/lobby?view=community'
const rep = (c: string, n = 24) => c.repeat(n)
const hex = (n: number) => n.toString(16).padStart(36, '0')
const rng = (e: number) => ({ startSeed: 0, endSeedExclusive: e })
const sum = (o: Partial<SearchSummary> = {}): SearchSummary => ({
  run: rep('a', 36),
  target: 'R',
  challenges: [],
  tested: 1e5,
  rate: 5e6,
  matches: 1,
  seeds: [{ code: 'AAA-AAA-AAA' }],
  phase: 'searching',
  ...o,
})
const msg = (r: worker.ClusterRoom, ws: h.FakeCfSocket, d: object) =>
  r.webSocketMessage(ws, JSON.stringify(d))
const hello = { type: 'hello', version: proto.VERSION, engine: h.WASM_HASH }
const hi = (r: object) => ({ ...hello, ...r })
const dev = { name: 'Bot', kind: 'browser' as const, capacity: 1024 }
const scan = (end = 1000, o = {}) => {
  const queryJson = '{"requirements":[{"kind":"ring"}]}'
  const b = { type: 'scan' as const, slot: 0, job: -1, queryJson }
  return { ...b, range: rng(end), ...o }
}
const prog = (job: number, from: number, to: number) => {
  return { type: 'progress' as const, job, from, to, matches: [] }
}
const view = async (l: worker.ClusterLobby) =>
  (await (await l.fetch(new Request(VIEW))).json()) as View
const hdr = (b: Record<string, string>, ip?: string) =>
  ip ? { ...b, 'cf-connecting-ip': ip } : b

async function dial(env: H['env'], rid: string, ip?: string) {
  const headers = hdr({ upgrade: 'websocket', origin: h.ORIGIN }, ip)
  const u = `${h.ORIGIN}${proto.SOCKET_PATH}?room=${rid}`
  await worker.handleWorkerRequest(h.makeRequest(u, { headers }), env)
  const ws = pairs.at(-1)?.[1]
  if (!ws) throw new Error('Expected socket')
  return ws
}

async function openRoom(x: H, listed = true, ip?: string) {
  const headers = hdr({ origin: h.ORIGIN, 'sec-fetch-site': 'same-origin' }, ip)
  const r = h.makeRequest(`${h.ORIGIN}${proto.ROOMS_PATH}`, {
    method: 'POST',
    headers,
  })
  const d = (await (await worker.handleWorkerRequest(r, x.env)).json()) as {
    room: string
    token: string
  }
  const entry = x.rooms.get(d.room)
  if (!entry) throw new Error('Expected room')
  const hostWs = await dial(x.env, d.room, ip)
  await msg(entry.room, hostWs, hi(proto.claimHost(d.token)))
  if (!listed) return { ...d, entry, hostWs, joinToken: '' }
  const c = { type: 'community', enabled: true, listed: true, searching: true }
  await msg(entry.room, hostWs, { ...c, title: 'Hunt' })
  const ev = hostWs.events().at(-1) as { invite: { token: string } }
  return { ...d, entry, hostWs, joinToken: ev.invite.token }
}

it('bounds ranges, 0ms credits, per-contributor slots, empty queryJson, and hibernation', () => {
  const max = proto.MAX_RANGE_SEEDS
  const s = scan(max)
  expect(proto.validAssignment(s, 1)).toBe(true)
  expect(proto.validAssignment({ ...s, queryJson: ' ' }, 1)).toBe(false)
  expect(proto.validAssignment(scan(max + 1), 1)).toBe(false)
  const z = sum({ tested: 0, matches: 0, seeds: [] })
  expect(actMod.readSummary({ ...z, rate: 5e7 })).toBeUndefined()
  expect(actMod.readSummary({ ...z, rate: 0 })).toBeDefined()
  const act = new actMod.PublicActivity()
  const t0 = 1_000_000
  const id = rep('c', 16)
  act.command('p1', { ...s, queryJson: '' }, t0)
  act.report('p1', id, prog(-1, 0, 1e4), t0 + 1e3)
  expect(act.drain()).toEqual([])
  act.command('p1', s, t0)
  act.command('p1', { ...s, slot: 1, job: -2 }, t0)
  act.report('p1', id, prog(-1, 0, 1e5), t0)
  act.report('p1', id, prog(-1, 1e5, 2e5), t0)
  expect(act.hasCredits()).toBe(false)
  const res = new actMod.PublicActivity()
  res.restore(act.snapshot())
  res.report('p1', id, prog(-1, 2e5, 7e5), t0 + 1e3)
  res.report('p1', id, prog(-2, 0, 7e5), t0 + 1e3)
  expect(res.drain()).toEqual([{ id, tested: 250_000 }])
})

it('enforces lobby spoofing, rate caps, /remove auth, find caps, eviction, and recovery', async () => {
  const st = new h.FakeState()
  const spy = spyOn(st.storage, 'get').mockRejectedValueOnce(new Error('io'))
  let lobby = new worker.ClusterLobby(st)
  await expect(lobby.fetch(new Request(VIEW))).rejects.toThrow('io')
  spy.mockRestore()
  expect((await lobby.fetch(new Request(VIEW))).ok).toBe(true)
  const base = { room: rep('r'), joinToken: rep('j', 32), title: 'T' }
  const full = { ...base, helpers: 0, searching: true }
  const post = (b: object, hash = '', path = '/upsert') => {
    const u = `https://lobby.internal${path}`
    const data =
      path === '/upsert' ? { ...full, shpdVersion: SHPD_VERSION, ...b } : b
    const headers: Record<string, string> = hash
      ? { 'x-client-hash': hash }
      : {}
    const init = { method: 'POST', headers, body: JSON.stringify(data) }
    return lobby.fetch(h.makeRequest(u, init))
  }
  const snap = () => view(lobby)
  const id = rep('e', 16)
  const bad = sum({ tested: 0, matches: 0, seeds: [], rate: 5e7 })
  await post({ summary: bad, credits: [{ id, tested: 500 }] })
  await post({ room: rep('u'), credits: [{ id, tested: 9 }] }, '', '/remove')
  expect((await snap()).leaders).toEqual([])
  const tiny = sum({ phase: 'completed', tested: 1, rate: 5e7 })
  await post({ searching: false, summary: tiny })
  const v1 = await snap()
  expect([v1.history.length, v1.searches[0]?.summary?.rate]).toEqual([0, 10])
  await post({ helpers: 1, summary: sum({ rate: 5e7 }) })
  expect((await snap()).searches[0]?.summary?.rate).toBe(4_000_000)
  await post({ helpers: 0, summary: sum({ rate: 5e7 }) })
  expect((await snap()).searches[0]?.summary?.rate).toBe(2_000_000)
  const [r1, r2, r3] = [rep('1'), rep('2'), rep('3')]
  const s1 = (await post({ room: r1 }, 'ox')).status
  const s2 = (await post({ room: r2 }, 'ox')).status
  const c3 = { room: r3, credits: [{ id, tested: 9 }] }
  expect([s1, s2, (await post(c3, 'ox')).status]).toEqual([200, 200, 429])
  expect((await snap()).leaders).toEqual([])
  for (let i = 1; i <= 8; i++)
    await post({ room: r1, summary: sum({ run: hex(i) }) }, 'ox')
  await post({ room: r1 }, 'ox', '/remove')
  lobby = new worker.ClusterLobby(st)
  await post({ room: r1, summary: sum({ run: hex(9) }) }, 'ox')
  for (let i = 10; i <= 20; i++)
    await post({ room: r2, summary: sum({ run: hex(i) }) }, 'ox')
  expect((await snap()).finds.length).toBeLessThanOrEqual(13)
  const idle = rep('a')
  await post({ room: idle, searching: false, helpers: 0 })
  for (let i = 0; i < 101; i++)
    await post({ room: `s${String(i).padStart(23, '0')}`, helpers: 2 })
  expect((await snap()).searches.some((s) => s.room === idle)).toBe(false)
})

it('probes idle sockets, blocks self-helpers, throttles toggles, and guards races', async () => {
  const x = h.makeWorkerHarness()
  let calls = 0
  let release = () => {}
  let hold = false
  const origGet = x.env.CLUSTER_LOBBY.get
  x.env.CLUSTER_LOBBY.get = (id) => ({
    fetch: async (input, init) => {
      calls++
      if (hold) await new Promise<void>((r) => (release = r))
      return origGet(id).fetch(input, init)
    },
  })
  let now = Date.now()
  const clock = spyOn(Date, 'now').mockImplementation(() => now)
  const readLobby = () => view(new worker.ClusterLobby(x.lobbyState))
  try {
    const r = await openRoom(x, true, '1.2.3.4')
    const { room: rid, token, entry, hostWs, joinToken } = r
    const send = (ws: h.FakeCfSocket, d: object) => msg(entry.room, ws, d)
    const pong = (ws: h.FakeCfSocket) => entry.room.webSocketMessage(ws, 'pong')
    const tick = async (ms: number) => {
      now += ms
      await entry.room.alarm()
    }
    expect(entry.state.storage.alarmAt).toBeGreaterThan(now + rh.HANDSHAKE_MS)
    const n0 = calls
    const t0 = { type: 'community', enabled: true, listed: true }
    await send(hostWs, { ...t0, searching: false })
    await send(hostWs, { ...t0, searching: true })
    await send(hostWs, { type: 'configure', id: 'missing', enabled: false })
    expect(calls).toBe(n0)
    const hNow = await dial(x.env, rid, '1.2.3.4')
    await send(hNow, hi(proto.claimHost(token)))
    const att = hostWs.deserializeAttachment() as SocketAttachment
    expect(att.kind).toBe('pending')
    await send(hNow, { ...t0, searching: true })
    const j = (p: string) =>
      hi({ role: 'join', token: joinToken, device: dev, proof: p })
    const selfWs = await dial(x.env, rid, '1.2.3.4')
    await send(selfWs, j(rep('a', 64)))
    const sEv = selfWs.events()[0] as { peer: { id: string; capacity: number } }
    expect(sEv.peer.capacity).toBe(64)
    await send(hNow, { type: 'send', id: sEv.peer.id, command: scan() })
    now += 1_000
    await send(selfWs, prog(-1, 0, 1000))
    const vSelf = await readLobby()
    expect([vSelf.searches[0]?.helpers, vSelf.leaders.length]).toEqual([0, 0])
    const helper = await dial(x.env, rid, '9.9.9.9')
    await send(helper, j(rep('b', 64)))
    const pEv = helper.events()[0] as { peer: { id: string }; token: string }
    await send(hNow, { type: 'send', id: pEv.peer.id, command: scan() })
    now += 1_000
    await send(helper, prog(-1, 0, 500))
    await tick(rh.LOBBY_REFRESH_MS + 1_000)
    expect((await readLobby()).leaders[0]?.tested).toBe(500)
    entry.room = new worker.ClusterRoom(entry.state, x.env)
    await Promise.all([pong(hNow), pong(helper)])
    await tick(rh.LOBBY_REFRESH_MS + 1_000)
    expect((await readLobby()).leaders[0]?.tested).toBe(500)
    entry.room = new worker.ClusterRoom(entry.state, x.env)
    await tick(rh.IDLE_PROBE_MS)
    expect([helper.closed, helper.sent.includes('ping')]).toEqual([
      undefined,
      true,
    ])
    await Promise.all([pong(hNow), pong(helper)])
    await tick(rh.PROBE_GRACE_MS + 1_000)
    expect(helper.closed).toBeUndefined()
    await tick(rh.IDLE_PROBE_MS)
    await pong(hNow)
    await tick(rh.PROBE_GRACE_MS + 1_000)
    expect(helper.closed?.code).toBe(4000)
    const h2 = await dial(x.env, rid, '9.9.9.9')
    await send(h2, hi({ role: 'resume', token: pEv.token }))
    hNow.readyState = 3
    await entry.room.webSocketClose(hNow)
    await tick(HOST_GRACE_MS + 1_000)
    expect(h2.closed?.code).toBe(4003)
    hold = true
    const raw = entry.state.storage.data.get('room') as Record<string, unknown>
    raw.idleExpiresAt = 1
    raw.wasListed = true
    entry.room = new worker.ClusterRoom(entry.state, x.env)
    const task = entry.room.alarm()
    await Promise.resolve()
    const newcomer = await dial(x.env, rid, '9.9.9.9')
    release()
    await task
    hold = false
    expect(entry.state.storage.data.size).toBeGreaterThan(0)
    expect(newcomer.readyState).toBe(1)
    const u = await openRoom(x, false, '4.4.4.4')
    now += rh.IDLE_PROBE_MS + 1_000
    await u.entry.room.alarm()
    expect(u.hostWs.closed).toBeUndefined()
    expect(u.hostWs.sent).toContain('ping')
    const fs = new h.FakeState()
    const s = spyOn(fs.storage, 'get').mockRejectedValueOnce(new Error('io'))
    const br = new worker.ClusterRoom(fs, x.env)
    const body = JSON.stringify({ room: rep('q'), engine: h.WASM_HASH })
    const ir = () =>
      h.makeRequest('https://room.internal/init', { method: 'POST', body })
    await expect(br.fetch(ir())).rejects.toThrow('io')
    s.mockRestore()
    const [i1, i2] = await Promise.all([br.fetch(ir()), br.fetch(ir())])
    expect([i1.status, i2.status].sort()).toEqual([200, 409])
    const fail = { fetch: async () => new Response('e', { status: 500 }) }
    const err = { idFromName: () => 'g', get: () => fail }
    const rs = new h.FakeState()
    const hub = new Hub(h.WASM_HASH)
    hub.activity.restoreCredits([{ id: rep('a', 16), tested: 123 }])
    const rv = { room: rep('w'), hub: hub.snapshot(), idleExpiresAt: 1 }
    await rs.storage.put('room', { ...rv, wasListed: true })
    await new worker.ClusterRoom(rs, { ...x.env, CLUSTER_LOBBY: err }).alarm()
    expect(rs.storage.data.size).toBe(1)
  } finally {
    clock.mockRestore()
  }
})
