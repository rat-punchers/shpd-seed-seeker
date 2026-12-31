import { afterEach, beforeEach, expect, it } from 'bun:test'
import {
  claimHost,
  LOBBY_PATH,
  ROOMS_PATH,
  SOCKET_PATH,
  VERSION,
} from '../../../src/features/environments/protocol'
import {
  ClusterRoom,
  handleWorkerRequest,
  resetManifestCache,
} from '../../../worker/index'
import {
  FakeCfSocket,
  makeRequest,
  makeWorkerHarness,
  NATIVE_ENGINE,
  ORIGIN,
  WASM_HASH,
} from './worker-harness'

let createdPairs: [FakeCfSocket, FakeCfSocket][] = []
const originalPair = globalThis.WebSocketPair

beforeEach(() => {
  createdPairs = []
  resetManifestCache()
  globalThis.WebSocketPair = class {
    0: FakeCfSocket
    1: FakeCfSocket
    constructor() {
      this[0] = new FakeCfSocket()
      this[1] = new FakeCfSocket()
      createdPairs.push([this[0], this[1]])
    }
  }
})

afterEach(() => {
  globalThis.WebSocketPair = originalPair
})

it('enforces origin, upgrade, and room validation without polluting storage', async () => {
  const { env, rooms } = makeWorkerHarness()

  const badOrigin = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${ROOMS_PATH}`, {
      method: 'POST',
      headers: { origin: 'https://evil.example' },
    }),
    env
  )
  expect(badOrigin.status).toBe(403)

  const noUpgrade = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${SOCKET_PATH}?room=${'a'.repeat(24)}`),
    env
  )
  expect(noUpgrade.status).toBe(426)

  const badRoom = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${SOCKET_PATH}?room=too-short`, {
      headers: { upgrade: 'websocket' },
    }),
    env
  )
  expect(badRoom.status).toBe(400)

  const missingRoomId = 'b'.repeat(24)
  const missing = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${SOCKET_PATH}?room=${missingRoomId}`, {
      headers: { upgrade: 'websocket' },
    }),
    env
  )
  expect(missing.status).toBe(404)
  expect(rooms.get(missingRoomId)?.state.storage.puts).toBe(0)

  const crossWs = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${SOCKET_PATH}?room=${missingRoomId}`, {
      headers: { upgrade: 'websocket', origin: 'https://evil.example' },
    }),
    env
  )
  expect(crossWs.status).toBe(403)
})

it('runs reusable community links, public lobby, hibernation wake, and zero hot-path writes', async () => {
  const { env, rooms } = makeWorkerHarness()

  const create = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${ROOMS_PATH}`, {
      method: 'POST',
      headers: { origin: ORIGIN, 'sec-fetch-site': 'same-origin' },
    }),
    env
  )
  expect(create.status).toBe(200)
  const {
    room: roomId,
    token: hostToken,
    engine,
  } = (await create.json()) as {
    room: string
    token: string
    engine: string
  }
  expect(engine).toBe(WASM_HASH)

  const entry = rooms.get(roomId)
  if (!entry) throw new Error('Expected room entry')

  const wsRes = await handleWorkerRequest(
    makeRequest(`${ORIGIN}${SOCKET_PATH}?room=${roomId}`, {
      headers: { upgrade: 'websocket', origin: ORIGIN },
    }),
    env
  )
  expect(wsRes.status).toBe(101)
  const hostWs = createdPairs.at(-1)?.[1]
  if (!hostWs) throw new Error('Expected host socket')
  const claim = claimHost(hostToken)
  await entry.room.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: 'hello',
      version: VERSION,
      engine: WASM_HASH,
      ...claim,
    })
  )
  expect(hostWs.events().at(-1)).toEqual({ type: 'roster', peers: [] })

  await entry.room.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: 'community',
      enabled: true,
      listed: true,
      title: 'Ring of Wealth +3',
      searching: true,
    })
  )
  const communityMsg = hostWs.events().at(-1) as {
    type: string
    invite: { token: string }
    listed: boolean
    title: string
  }
  expect(communityMsg.type).toBe('community')
  expect(communityMsg.listed).toBe(true)
  const joinToken = communityMsg.invite.token

  const lobbyBefore = (await (
    await handleWorkerRequest(new Request(`${ORIGIN}${LOBBY_PATH}`), env)
  ).json()) as {
    searches: Array<{
      room: string
      helpers: number
      searching: boolean
      title: string
    }>
  }
  expect(lobbyBefore.searches).toHaveLength(1)
  expect(lobbyBefore.searches[0]).toMatchObject({
    room: roomId,
    title: 'Ring of Wealth +3',
    helpers: 0,
    searching: true,
  })

  const joinHelper = async (name: string, kind: 'browser' | 'native') => {
    const res = await handleWorkerRequest(
      makeRequest(`${ORIGIN}${SOCKET_PATH}?room=${roomId}`, {
        headers: {
          upgrade: 'websocket',
          'cf-connecting-ip': kind === 'browser' ? '192.0.2.11' : '192.0.2.12',
          ...(kind === 'browser' ? { origin: ORIGIN } : {}),
        },
      }),
      env
    )
    expect(res.status).toBe(101)
    const ws = createdPairs.at(-1)?.[1]
    if (!ws) throw new Error('Expected helper socket')
    await entry.room.webSocketMessage(
      ws,
      JSON.stringify({
        type: 'hello',
        version: VERSION,
        engine: kind === 'native' ? NATIVE_ENGINE : WASM_HASH,
        role: 'join',
        token: joinToken,
        device: { name, kind, capacity: 2 },
      })
    )
    return ws
  }

  const browserHelper = await joinHelper('Laptop', 'browser')
  const nativeHelper = await joinHelper('Phone', 'native')
  const pairedBrowser = browserHelper.events()[0] as {
    type: string
    peer: { id: string }
  }
  expect(pairedBrowser.type).toBe('paired')
  expect(nativeHelper.events()[0].type).toBe('paired')

  const lobbyTwo = (await (
    await handleWorkerRequest(new Request(`${ORIGIN}${LOBBY_PATH}`), env)
  ).json()) as { searches: Array<{ helpers: number }> }
  expect(lobbyTwo.searches[0]?.helpers).toBe(2)

  // Simulate hibernation: recreate ClusterRoom over the SAME storage + sockets.
  entry.room = new ClusterRoom(entry.state, env)
  const putsBeforeHotPath = entry.state.storage.puts
  await entry.room.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: 'send',
      id: pairedBrowser.peer.id,
      command: {
        type: 'scan',
        slot: 0,
        job: -1,
        range: { startSeed: 0, endSeedExclusive: 256 },
        queryJson: '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}',
      },
    })
  )
  expect(browserHelper.events().at(-1)?.type).toBe('scan')
  await entry.room.webSocketMessage(
    browserHelper,
    JSON.stringify({
      type: 'progress',
      job: -1,
      from: 0,
      to: 256,
      matches: [],
    })
  )
  await entry.room.webSocketMessage(browserHelper, 'pong')
  expect(entry.state.storage.puts).toBe(putsBeforeHotPath)
  expect(hostWs.events().at(-1)?.type).toBe('report')

  // Simulate hibernation + host disconnect (Cloudflare removes hostWs first).
  entry.room = new ClusterRoom(entry.state, env)
  hostWs.readyState = 3
  await entry.room.webSocketClose(hostWs)
  expect(browserHelper.events().at(-1)).toEqual({ type: 'stop' })
  expect(nativeHelper.events().at(-1)).toEqual({ type: 'stop' })

  const lobbyAfter = (await (
    await handleWorkerRequest(new Request(`${ORIGIN}${LOBBY_PATH}`), env)
  ).json()) as { searches: unknown[] }
  expect(lobbyAfter.searches).toEqual([])

  // Disconnect remaining helpers and expire idle TTL -> storage deleted.
  browserHelper.readyState = 3
  await entry.room.webSocketClose(browserHelper)
  nativeHelper.readyState = 3
  await entry.room.webSocketClose(nativeHelper)
  const saved = entry.state.storage.data.get('room') as {
    idleExpiresAt: number
  }
  saved.idleExpiresAt = Date.now() - 1
  entry.room = new ClusterRoom(entry.state, env)
  await entry.room.alarm()
  expect(entry.state.storage.data.size).toBe(0)
})
