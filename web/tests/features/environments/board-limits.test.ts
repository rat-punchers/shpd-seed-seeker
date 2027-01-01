import { afterEach, describe, expect, it, spyOn } from 'bun:test'
import { SHPD_VERSION } from '../../../src/engine/constants'
import { claimHost, VERSION } from '../../../src/features/environments/protocol'
import worker, { ClusterLobby, ClusterRoom } from '../../../worker/index'
import { LobbySyncer } from '../../../worker/room-sync'
import * as h from './worker-harness'

const origWs = globalThis.WebSocketPair
let clock: ReturnType<typeof spyOn> | undefined

afterEach(() => {
  clock?.mockRestore()
  clock = undefined
  globalThis.WebSocketPair = origWs
})

describe('Public board per-IP limits & token bucket', () => {
  it('enforces 2 active rooms/IP and persisted 2-posts/min token bucket with Retry-After', async () => {
    let now = 1_760_000_000_000
    clock = spyOn(Date, 'now').mockImplementation(() => now)
    const state = new h.FakeState()
    let lobby = new ClusterLobby(state)
    const post = (path: string, body: object) =>
      lobby.fetch(
        h.makeRequest(`https://lobby.internal${path}`, {
          method: 'POST',
          body: JSON.stringify(body),
        })
      )
    const listing = (room: string, title = 'Wealth hunt') => ({
      room,
      title,
      joinToken: 'b'.repeat(32),
      helpers: 1,
      searching: true,
      shpdVersion: SHPD_VERSION,
      ownerHash: '1'.repeat(16),
    })

    expect((await post('/upsert', listing('a'.repeat(24)))).status).toBe(200)
    expect((await post('/upsert', listing('b'.repeat(24)))).status).toBe(200)
    expect((await post('/upsert', listing('c'.repeat(24)))).status).toBe(429)

    // Removing room 1 frees an active slot, but bucket is still empty -> 429 + Retry-After.
    expect((await post('/remove', { room: 'a'.repeat(24) })).status).toBe(200)
    const relist = await post('/upsert', listing('c'.repeat(24)))
    expect(relist.status).toBe(429)
    expect(Number(relist.headers.get('Retry-After'))).toBeGreaterThanOrEqual(25)

    // Rename on existing room consumes a post token -> 429; same-title heartbeat -> 200.
    expect(
      (await post('/upsert', listing('b'.repeat(24), 'Renamed'))).status
    ).toBe(429)
    expect((await post('/upsert', listing('b'.repeat(24)))).status).toBe(200)

    // Token bucket persists across DO hibernation and refills 1 token after 30s.
    lobby = new ClusterLobby(state)
    expect((await post('/upsert', listing('c'.repeat(24)))).status).toBe(429)
    now += 31_000
    expect((await post('/upsert', listing('c'.repeat(24)))).status).toBe(200)
  })

  it('backs off LobbySyncer on 429 Retry-After and ignores no-op community updates', async () => {
    const now = 1_760_100_000_000
    clock = spyOn(Date, 'now').mockImplementation(() => now)
    let calls = 0
    const fakeEnv = {
      CLUSTER_LOBBY: {
        idFromName: (n: string) => n,
        get: () => ({
          fetch: async () => {
            calls++
            return new Response('rate limited', {
              status: 429,
              headers: { 'Retry-After': '45' },
            })
          },
        }),
      },
    } as unknown as ReturnType<typeof h.makeWorkerHarness>['env']
    const fakeHub = {
      nativeEngine: h.NATIVE_ENGINE,
      lobbyListing: () => ({
        title: 'Test',
        joinToken: 'b'.repeat(32),
        helpers: 1,
        searching: false,
      }),
      activity: { drain: () => [], restoreCredits: () => {} },
    } as unknown as Parameters<LobbySyncer['sync']>[1] extends () => {
      hub?: infer H
    }
      ? NonNullable<H>
      : never
    const syncer = new LobbySyncer()
    const res = await syncer.sync(
      fakeEnv,
      () => ({
        roomId: 'a'.repeat(24),
        hub: fakeHub,
        wasListed: false,
        ownerHash: '1'.repeat(16),
      }),
      () => {},
      async () => {}
    )
    expect(res.ok).toBe(false)
    expect(calls).toBe(1)
    expect(syncer.shouldSync('toggle', false, now + 10_000, false)).toBe(false)
    expect(syncer.shouldSync('toggle', false, now + 46_000, false)).toBe(true)

    // Identical no-op community frame causes 0 extra storage puts in ClusterRoom.
    globalThis.WebSocketPair = class {
      0 = new h.FakeCfSocket()
      1 = new h.FakeCfSocket()
    } as unknown as typeof WebSocketPair
    const { env } = h.makeWorkerHarness()
    const state = new h.FakeState()
    const room = new ClusterRoom(state, env)
    const init = await room.fetch(
      new Request('https://room.internal/init', {
        method: 'POST',
        body: JSON.stringify({
          room: 'd'.repeat(24),
          engine: h.WASM_HASH,
          nativeEngine: h.NATIVE_ENGINE,
        }),
      })
    )
    const { token } = (await init.json()) as { token: string }
    await room.fetch(
      new Request('https://room.internal/socket', {
        headers: { 'x-client-hash': '2'.repeat(16) },
      })
    )
    const host = state.sockets[0] as h.FakeCfSocket
    await room.webSocketMessage(
      host,
      JSON.stringify({
        type: 'hello',
        version: VERSION,
        engine: h.WASM_HASH,
        ...claimHost(token),
      })
    )
    const comm = JSON.stringify({
      type: 'community',
      enabled: true,
      listed: true,
      title: 'Stable Title',
      searching: false,
    })
    await room.webSocketMessage(host, comm)
    const putsAfterFirst = state.storage.puts
    await room.webSocketMessage(host, comm)
    expect(state.storage.puts).toBe(putsAfterFirst)

    // Heartbeat flood closes room socket with 4001.
    for (let i = 0; i < 13; i++) await room.webSocketMessage(host, 'ping')
    expect(host.closed?.code).toBe(4001)
  })

  it('rejects random room IDs at edge with 0 DO calls and rate-limits before= pagination', async () => {
    const { env, rooms } = h.makeWorkerHarness()
    env.POW_SECRET = 'real-private-server-secret-99999999'
    const bad = await worker.fetch(
      h.makeRequest(`${h.ORIGIN}/cluster/socket?room=${'z'.repeat(24)}`, {
        headers: {
          origin: h.ORIGIN,
          upgrade: 'websocket',
          'cf-connecting-ip': '198.51.100.7',
        },
      }),
      env
    )
    expect(bad.status).toBe(404)
    expect(rooms.size).toBe(0)

    let saw429 = false
    for (let i = 0; i < 16; i++) {
      const r = await worker.fetch(
        h.makeRequest(`${h.ORIGIN}/cluster/lobby?view=community&before=10`, {
          headers: { 'cf-connecting-ip': '198.51.100.88' },
        }),
        env
      )
      if (r.status === 429) saw429 = true
    }
    expect(saw429).toBe(true)
  })
})
