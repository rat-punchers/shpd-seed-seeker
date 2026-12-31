import { afterEach, beforeAll, beforeEach, expect, it, spyOn } from 'bun:test'
import { syncBrowserRoute } from '../../../src/app/route'
import { totals } from '../../../src/features/environments/CommunityStats'
import { MAX_PUBLIC_RATE } from '../../../src/features/environments/community'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  disconnectCloud,
  openCluster,
} from '../../../src/features/environments/entry'
import {
  $communityBoost,
  PoolBoostClient,
  setCommunityBoost,
} from '../../../src/features/environments/pool-boost'
import type {
  Assignment,
  Environment,
  HostRequest,
} from '../../../src/features/environments/protocol'
import {
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import { RESULT_CAP } from '../../../src/features/search/coordinator-state'
import { loadEngine } from '../../engine/engine'
import { baseQuery, installStubWorkers, waitForFilter } from './harness'

const savedController = controller.state
const savedFetch = globalThis.fetch
const sent: Assignment[] = []
let coordinator: SearchCoordinator
let sendSpy: ReturnType<typeof spyOn> | undefined

beforeAll(loadEngine)

beforeEach(() => {
  sent.length = 0
  sendSpy = spyOn(controller, 'send').mockImplementation((msg: HostRequest) => {
    if (msg.type === 'send' && msg.command.type === 'scan')
      sent.push(msg.command)
  })
  coordinator = new SearchCoordinator(100_000)
})

afterEach(() => {
  coordinator.cancel()
  setCommunityBoost(false)
  sendSpy?.mockRestore()
  sendSpy = undefined
  controller.set(savedController)
  $contributions.set(undefined)
  Object.assign(globalThis, { fetch: savedFetch })
})

installStubWorkers()

it('suppresses Community boost in clustered searches to prevent private query leaks', async () => {
  const fetchCalls: string[] = []
  Object.assign(globalThis, {
    fetch: async (url: string) => {
      fetchCalls.push(url)
      return new Response('{}', { status: 500 })
    },
  })
  setCommunityBoost(true)
  expect($communityBoost.state).toBe(true)
  controller.set({
    status: 'online',
    local: false,
    cloud: true,
    room: 'a'.repeat(24),
    peers: [],
  })
  coordinator.start(baseQuery, 1)
  await waitForFilter()
  expect(fetchCalls).toEqual([])
})

it('caps public cloud helper slots at 64 and completes saturated clustered runs on cancel', async () => {
  const greedy: Environment = {
    id: 'greedy',
    name: 'Greedy',
    kind: 'browser',
    capacity: 256,
    workers: 256,
    online: true,
    enabled: true,
  }
  controller.set({
    status: 'online',
    local: false,
    cloud: true,
    room: 'b'.repeat(24),
    peers: [greedy],
  })
  coordinator.start(baseQuery, 1)
  await waitForFilter()
  expect(sent).toHaveLength(64)
  expect(searchStore.state.workerCount).toBe(64)

  // When a clustered run is saturated, cancel finishes with 'completed'.
  searchStore.setState((s) => ({
    ...s,
    matches: Array.from({ length: RESULT_CAP }, (_, i) => ({
      value: i + 1,
      code: 'AAA-AAA-AAA',
    })),
  }))
  coordinator.cancel()
  expect(searchStore.state.state).toBe('completed')
})

it('aborts PoolBoostClient before submit if controller leaves standalone mid-PoW', async () => {
  class MockSocket {
    static readonly OPEN = 1
    static instances: MockSocket[] = []
    readyState = MockSocket.OPEN
    sent: string[] = []
    closed = false
    private listeners = new Map<string, (() => void)[]>()
    constructor() {
      MockSocket.instances.push(this)
    }
    addEventListener(type: string, fn: () => void) {
      const list = this.listeners.get(type) ?? []
      list.push(fn)
      this.listeners.set(type, list)
    }
    send(data: string) {
      this.sent.push(data)
    }
    close() {
      this.closed = true
    }
  }
  const savedWs = globalThis.WebSocket
  let resolveFetch!: (res: Response) => void
  Object.assign(globalThis, {
    WebSocket: MockSocket,
    fetch: () =>
      new Promise<Response>((resolve) => {
        resolveFetch = resolve
      }),
  })
  try {
    controller.set({ status: 'standalone', local: true, peers: [] })
    const client = new PoolBoostClient(
      1,
      1,
      JSON.stringify(baseQuery),
      0,
      1e-9,
      () => {},
      'https://example.test'
    )
    await Bun.sleep(5)
    // User connects to a private cloud cluster before challenge/PoW finishes.
    controller.set({
      status: 'connecting',
      local: true,
      cloud: true,
      room: 'c'.repeat(24),
      peers: [],
    })
    resolveFetch(
      new Response(JSON.stringify({ challenge: 'abc', bits: 0 }), {
        status: 200,
      })
    )
    await Bun.sleep(20)
    expect(MockSocket.instances).toEqual([])
    client.stop()
  } finally {
    Object.assign(globalThis, { WebSocket: savedWs })
  }
})

it('disables community boost on disconnectCloud and strips room/join/host tokens on all routes', () => {
  setCommunityBoost(true)
  controller.set({
    status: 'online',
    local: true,
    cloud: true,
    room: 'd'.repeat(24),
    peers: [],
  })
  disconnectCloud()
  expect($communityBoost.state).toBe(false)
  expect(controller.state.status).toBe('standalone')

  const replaced: string[] = []
  const replace = spyOn(history, 'replaceState').mockImplementation(
    (_state, _title, url) => replaced.push(String(url))
  )
  try {
    const room = 'e'.repeat(24)
    const tok = 'f'.repeat(32)
    const joinUrl = new URL(
      `https://example.test/join/?room=${room}#join=${tok}`
    )
    const enrollment = openCluster(joinUrl)
    expect(enrollment?.invitation).toBe(tok)
    expect(enrollment?.endpoint.room).toBe(room)
    expect(joinUrl.search).toBe('')
    expect(joinUrl.hash).toBe('')
    expect(replaced.at(-1)).toBe('/join')

    const findUrl = new URL(`https://example.test/find#host=${tok}`)
    openCluster(findUrl)
    expect(findUrl.hash).toBe('')
    expect(replaced.at(-1)).toBe('https://example.test/find')

    syncBrowserRoute(
      new URL(`https://example.test/find?room=${room}#join=${tok}`)
    )
    expect(replaced.at(-1)).not.toContain(tok)
    expect(replaced.at(-1)).not.toContain(room)
  } finally {
    replace.mockRestore()
  }
})

it('clamps summed CommunityStats live rate across active rooms to MAX_PUBLIC_RATE', () => {
  const listing = {
    room: 'a'.repeat(24),
    joinToken: 'b'.repeat(32),
    title: 'T',
    helpers: 1,
    searching: true,
    updatedAt: 0,
    summary: {
      run: 'r',
      target: 't',
      challenges: [],
      tested: 1,
      rate: 40_000_000,
      matches: 0,
      seeds: [],
      phase: 'searching' as const,
    },
  }
  expect(
    totals({
      searches: [listing, listing],
      finds: [],
      leaders: [],
      history: [],
      now: 0,
    }).rate
  ).toBe(MAX_PUBLIC_RATE)
})
