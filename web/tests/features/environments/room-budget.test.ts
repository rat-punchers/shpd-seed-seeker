import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import {
  claimHost,
  MAX_FRAME_BYTES,
  VERSION,
} from '../../../src/features/environments/protocol'
import { ClusterRoom } from '../../../worker/room'
import type { StoredRoom } from '../../../worker/room-control'
import { ACTIVITY_PERSIST_MS } from '../../../worker/room-sync'
import { RoomTraffic } from '../../../worker/room-traffic'
import * as h from './worker-harness'

const original = globalThis.WebSocketPair
let now = Date.now()
let restoreClock: () => void
beforeEach(() => {
  globalThis.WebSocketPair = class {
    0 = new h.FakeCfSocket()
    1 = new h.FakeCfSocket()
  }
  const clock = spyOn(Date, 'now').mockImplementation(() => now)
  restoreClock = () => clock.mockRestore()
})
afterEach(() => {
  globalThis.WebSocketPair = original
  restoreClock()
})

async function runningRoom() {
  const state = new h.FakeState()
  const { env, lobby } = h.makeWorkerHarness()
  let room = new ClusterRoom(state, env)
  const init = await room.fetch(
    new Request('https://room.internal/init', {
      method: 'POST',
      body: JSON.stringify({
        room: 'a'.repeat(24),
        engine: h.WASM_HASH,
        nativeEngine: h.NATIVE_ENGINE,
      }),
    })
  )
  const { token } = (await init.json()) as { token: string }
  const send = (ws: h.FakeCfSocket, message: object) =>
    room.webSocketMessage(ws, JSON.stringify(message))
  const open = (ip: string) =>
    room.fetch(
      new Request('https://room.internal/socket', {
        headers: { 'x-client-hash': ip },
      })
    )
  const connect = async (credentials: object, ip = 'owner') => {
    await open(ip)
    const ws = state.sockets.at(-1)
    if (!ws) throw new Error('Missing socket')
    await send(ws, {
      type: 'hello',
      version: VERSION,
      engine: h.WASM_HASH,
      ...credentials,
    })
    return ws
  }
  const host = () => connect(claimHost(token))
  const first = await host()
  await send(first, {
    type: 'community',
    enabled: true,
    listed: true,
    searching: true,
  })
  const credentials = {
    role: 'join',
    token: first.events().at(-1).invite.token,
    proof: 'a'.repeat(64),
    device: { kind: 'browser', name: 'Helper', capacity: 64 },
  }
  const join = (ip = 'helper') => connect(credentials, ip)
  const helper = await join()
  const id = helper.events()[0].peer.id as string
  const dispatch = (ws: h.FakeCfSocket, slot = 0, stop = false) =>
    send(ws, {
      type: 'send',
      id,
      command: stop
        ? { type: 'stop', slot }
        : {
            type: 'scan',
            job: -slot - 1,
            slot,
            queryJson: '{"requirements":[{"kind":"ring"}]}',
            range: { startSeed: 0, endSeedExclusive: 256 },
          },
    })
  const saved = () => state.storage.data.get('room') as StoredRoom
  const wake = () => {
    room = new ClusterRoom(state, env)
  }
  return {
    first,
    open,
    join,
    helper,
    dispatch,
    host,
    state,
    lobby,
    send,
    saved,
    wake,
    get room() {
      return room
    },
  }
}

it('allows 64 slots every two seconds plus stops and retains the send budget across reconnects and wake', async () => {
  const r = await runningRoom()
  const puts = r.state.storage.puts
  for (let wave = 0; wave < 5; wave++) {
    if (wave > 0) now += 2_000
    for (let i = 0; i < 64; i++) await r.dispatch(r.first, i)
  }
  for (let i = 0; i < 64; i++) await r.dispatch(r.first, i, true)
  expect(r.helper.sent).toHaveLength(1 + 320 + 64)
  expect(r.state.storage.puts).toBe(puts)
  r.first.readyState = 3
  await r.room.webSocketClose(r.first)
  r.wake()
  const second = await r.host()
  for (let i = 0; i < 128; i++) await r.dispatch(second)
  expect(second.closed).toBeUndefined()
  await r.dispatch(second)
  expect(second.closed?.code).toBe(4001)
  const third = await r.host()
  await r.dispatch(third)
  expect(third.closed?.code).toBe(4001)
  expect(r.helper.events().filter((e) => e.type === 'scan')).toHaveLength(448)
  now += 10_001
  const fourth = await r.host()
  await r.dispatch(fourth)
  expect(r.helper.events().at(-1)?.type).toBe('scan')
})

it('isolates noisy helpers, counts unknown frames and keeps budgets across wake', async () => {
  const r = await runningRoom()
  const failed = { type: 'failed', job: -1 }
  for (let i = 0; i < 511; i++) await r.send(r.helper, failed)
  await r.send(r.helper, { type: 'unknown' })
  expect(r.first.events().filter((e) => e.type === 'report')).toHaveLength(511)
  const other = await r.join()
  r.wake()
  await r.send(r.helper, failed)
  expect(r.helper.closed?.code).toBe(4001)
  await r.send(other, failed)
  expect(r.first.events().at(-1)).toMatchObject({
    type: 'report',
    id: other.events()[0].peer.id,
    report: failed,
  })
  expect(other.closed ?? r.first.closed).toBeUndefined()
})

it('bounds host and helper bytes separately and expires report windows', () => {
  const traffic = new RoomTraffic()
  const frame = '{"type":"send"}'.padEnd(MAX_FRAME_BYTES, ' ')
  const member = { kind: 'member', id: 'one' } as const
  for (const [sender, limit] of [
    [{ kind: 'host' }, 64],
    [member, 16],
  ] as const) {
    for (let i = 0; i < limit; i++)
      expect(traffic.check(sender, frame, now)).toBe('allow')
    expect(traffic.check(sender, frame, now)).toBe('close')
  }
  expect(traffic.check({ ...member, id: 'two' }, frame, now)).toBe('allow')
  now += 10_000
  expect(traffic.snapshot().reports).toEqual([])
  expect(traffic.check(member, frame, now)).toBe('allow')
})

it('limits pending sockets per network and per room, including after wake', async () => {
  const r = await runningRoom()
  for (let i = 0; i < 4; i++) expect((await r.open('one')).status).toBe(101)
  r.wake()
  expect((await r.open('one')).status).toBe(429)
  for (let i = 0; i < 12; i++) expect((await r.open(`o${i}`)).status).toBe(101)
  expect((await r.open('last')).status).toBe(429)
})

it('propagates pending client hashes into the live roster and caps joins after wake', async () => {
  const r = await runningRoom()
  for (let i = 1; i < 8; i++) expect((await r.join()).closed).toBeUndefined()
  expect(r.saved().hub.members.every((m) => m.clientHash === 'helper')).toBe(
    true
  )
  r.wake()
  expect((await r.join()).closed?.code).toBe(4003)
  expect((await r.join('other')).closed).toBeUndefined()
  r.helper.readyState = 3
  await r.room.webSocketClose(r.helper)
  expect((await r.join()).closed).toBeUndefined()
})

it('preserves pending activity until it can be written without more reports', async () => {
  const r = await runningRoom()
  const prog = (from: number, to: number) =>
    r.send(r.helper, { type: 'progress', job: -1, from, to, matches: [] })
  const step = async (dt: number) => {
    await r.room.webSocketMessage(r.first, 'pong')
    await r.room.webSocketMessage(r.helper, 'pong')
    now += dt
    await r.room.alarm()
  }
  let puts = r.state.storage.puts
  await r.dispatch(r.first)
  now += 1_000
  await prog(0, 42)
  await step(ACTIVITY_PERSIST_MS - 1_001)
  expect(r.state.storage.puts).toBe(puts)
  await step(1)
  expect(r.state.storage.puts).toBe(++puts)
  now += 1_000
  await prog(42, 84)
  await step(ACTIVITY_PERSIST_MS)
  expect(r.state.storage.puts).toBe(++puts)
  expect(r.saved().hub.activity?.jobs?.[0]?.job.cursor).toBe(84)
  expect(r.saved().hub.activity?.credits?.[0]?.[1]).toBe(42)
  await step(ACTIVITY_PERSIST_MS)
  expect(r.state.storage.puts).toBe(++puts)
  await step(ACTIVITY_PERSIST_MS)
  expect(r.state.storage.puts).toBe(puts)
})

it('fails closed on invalid room credentials and hibernated socket roles', async () => {
  const r = await runningRoom()
  r.helper.serializeAttachment({
    connId: 'bad',
    kind: 'member',
    id: 'x'.repeat(65),
    connectedAt: now,
  })
  r.wake()
  await r.room.alarm()
  expect(r.helper.closed?.code).toBe(4003)
  r.saved().hub.hostDigest = 'malformed'
  r.wake()
  const response = await r.room.fetch(
    new Request('https://room.internal/socket')
  )
  expect(response.status).toBe(404)
  expect(r.first.closed?.code).toBe(4003)
})

it('keeps the controller settings budget separate and carries it across host replacement', async () => {
  const r = await runningRoom()
  const { id } = r.helper.events()[0].peer
  const configure = (ws: h.FakeCfSocket, name: string) =>
    r.send(ws, { type: 'configure', id, name })
  // The initial community update consumed one control frame.
  for (let i = 1; i < 30; i++) await configure(r.first, `Device ${i}`)
  expect(r.helper.events().at(-1).peer.name).toBe('Device 29')
  const replacement = await r.host()
  const count = r.helper.sent.length
  await configure(replacement, 'Over budget')
  expect(r.helper.sent).toHaveLength(count)
  await r.dispatch(replacement)
  expect(r.helper.events().at(-1).type).toBe('scan')
  now += 60_001
  await configure(replacement, 'Allowed')
  expect(r.helper.events().at(-1).peer.name).toBe('Allowed')
})

it('reattaches a valid in-flight lease and credits a contiguous prefix after wake', async () => {
  const r = await runningRoom()
  await r.dispatch(r.first)
  now += ACTIVITY_PERSIST_MS
  await r.room.alarm()
  expect(r.saved().hub.activity?.jobs?.[0]?.job.cursor).toBe(0)
  r.wake()
  now += 1_000
  await r.send(r.helper, {
    type: 'progress',
    job: -1,
    from: 0,
    to: 43,
    matches: [],
  })
  expect(r.first.events().at(-1).type).toBe('report')
  now += ACTIVITY_PERSIST_MS
  await r.room.alarm()
  const snap = await r.lobby
    .fetch(new Request('https://lobby.internal/lobby?view=community'))
    .then((res) => res.json())
  expect(r.saved().hub.activity?.jobs?.[0]?.job.cursor).toBe(43)
  expect(snap.leaders?.[0]?.tested).toBe(43)
})
