import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import * as frames from '../../../src/features/environments/client-frames'
import { parseCommunitySnapshot } from '../../../src/features/environments/community-snapshot'
import { Helper } from '../../../src/features/environments/helper'
import {
  $poolBoostStatus,
  PoolBoostClient,
} from '../../../src/features/environments/pool-boost'
import * as events from '../../../src/features/environments/pool-events'
import * as packets from '../../../src/features/environments/pool-packet-runner'
import * as pow from '../../../src/features/environments/pool-pow'
import * as pool from '../../../src/features/environments/pool-protocol'
import {
  $poolVolunteer,
  fetchPoolStatus,
  poolVolunteer,
} from '../../../src/features/environments/pool-volunteer'
import { MAX_FRAME_BYTES } from '../../../src/features/environments/protocol'
import { FindRow } from '../../../src/features/environments/SearchRows'
import { SpeedGraph } from '../../../src/features/environments/SpeedGraph'
import { TOTAL_SEEDS } from '../../../src/features/search/traversal'

const origin = 'https://example.test'
const token = 'a'.repeat(32)
const device = { name: 'Desk', kind: 'browser' as const, capacity: 96 }
const peer = {
  ...device,
  id: 'desk',
  capacity: 64,
  workers: 64,
  online: true,
  enabled: true,
}
const queryJson = ' { "requirements": [{"kind":"ring"}], "challenges":[] } '
const canonical = '{"requirements":[{"kind":"ring"}]}'
const range = { startSeed: 0, endSeedExclusive: 64 }
const work = { type: 'work', jobId: 'j.1', leaseId: 1, ...range, queryJson }

class Socket extends EventTarget {
  static OPEN = 1
  static latest: Socket
  readyState = 1
  sent: string[] = []
  onmessage?: (event: { data: string }) => void
  constructor() {
    super()
    Socket.latest = this
  }
  send(text: string) {
    this.sent.push(text)
  }
  receive(event: unknown) {
    const data = JSON.stringify(event)
    if (this.onmessage) this.onmessage({ data })
    else this.dispatchEvent(new MessageEvent('message', { data }))
  }
  close() {
    this.readyState = 3
  }
}

class ScanWorker extends EventTarget {
  static posted: { type: string; sessionId: number; queryJson?: string }[] = []
  onmessage?: (event: { data: unknown }) => void
  terminated = false
  postMessage(message: (typeof ScanWorker.posted)[number]) {
    ScanWorker.posted.push(message)
  }
  terminate() {
    this.terminated = true
  }
}

const original = {
  Worker: globalThis.Worker,
  WebSocket: globalThis.WebSocket,
  fetch: globalThis.fetch,
}
const volunteer = $poolVolunteer.state
const noLocation = typeof location === 'undefined'
beforeEach(() => {
  Object.assign(globalThis, { Worker: ScanWorker, WebSocket: Socket })
  ScanWorker.posted = []
})
afterEach(() => {
  poolVolunteer.stop()
  $poolVolunteer.set(volunteer)
  Object.assign(globalThis, original)
  if (noLocation) Reflect.deleteProperty(globalThis, 'location')
})

it('rejects non-objects and checks the UTF-8 frame budget before parsing', () => {
  for (const raw of ['null', '[]', 'false', '1', '"string"', '{']) {
    expect(events.volunteerEvent(raw)).toBeUndefined()
    expect(events.searcherEvent(raw)).toBeUndefined()
  }
  const large = JSON.stringify({
    type: 'error',
    message: 'é'.repeat(MAX_FRAME_BYTES / 2),
  })
  const parse = spyOn(JSON, 'parse')
  try {
    expect(frames.parseFrame(large)).toBeUndefined()
    expect(events.searcherEvent(large)).toBeUndefined()
    expect(events.volunteerEvent(large)).toBeUndefined()
    expect(parse).not.toHaveBeenCalled()
  } finally {
    parse.mockRestore()
  }
})

it('validates work before caching, stops on idle, and forgets jobs after teardown', () => {
  if (noLocation) Object.assign(globalThis, { location: { origin } })
  else
    (
      window as unknown as { happyDOM: { setURL(url: string): void } }
    ).happyDOM.setURL(origin)
  poolVolunteer.setWorkers(1)
  poolVolunteer.start()
  const socket = Socket.latest
  socket.receive(null)
  const welcome = { type: 'welcome', id: 'w', searches: 0, packetMs: 30 }
  socket.receive({ ...welcome, volunteers: {} })
  expect($poolVolunteer.state.status).toBe('connecting')
  socket.receive({ ...welcome, volunteers: 1 })
  for (const changes of [
    { queryJson: { toString: null } },
    { queryJson: '{}' },
    { queryJson: null },
    { startSeed: TOTAL_SEEDS, endSeedExclusive: TOTAL_SEEDS + 1 },
    { startSeed: -1 },
    { endSeedExclusive: pool.MAX_POOL_PACKET_SEEDS + 1 },
    { endSeedExclusive: 0 },
    { startSeed: 0.5 },
    { jobId: 'a/b' },
    { jobId: 'x'.repeat(65) },
    { leaseId: 0 },
    { leaseId: 2 ** 53 },
    { queryJson: undefined },
  ])
    socket.receive({ ...work, ...changes })
  expect(ScanWorker.posted).toHaveLength(0)
  expect($poolVolunteer.state.status).toBe('standby')
  socket.receive(work)
  expect(ScanWorker.posted[0]?.queryJson).toBe(canonical)
  socket.receive({ type: 'cancel', jobId: {} })
  socket.receive({ type: 'idle', volunteers: -1 })
  expect(ScanWorker.posted).toHaveLength(1)
  socket.receive({ type: 'idle', volunteers: 1 })
  expect(ScanWorker.posted.at(-1)?.type).toBe('search:stop')
  socket.receive({ ...work, leaseId: 2, queryJson: undefined })
  expect(ScanWorker.posted.at(-1)?.queryJson).toBe(canonical)
  socket.receive({ type: 'error', message: { toString: null } })
  expect(typeof $poolVolunteer.state.error).toBe('string')
  expect(frames.plainError(`a\u0000\n${'b'.repeat(300)}`)).toMatch(
    /^[ab ]{240}$/
  )
  poolVolunteer.start()
  Socket.latest.receive({ ...work, queryJson: undefined })
  expect(Socket.latest.sent.at(-1)).toContain('failed')
})

it('evicts the least recently used UTF-8 query to stay within 4 MiB and clears on teardown', () => {
  const runner = new packets.PoolPacketRunner(
    () => {},
    () => {}
  )
  const queries = runner.queries
  const text = 'é'.repeat(pool.MAX_POOL_QUERY_BYTES / 2)
  const limit = packets.MAX_CACHED_QUERY_BYTES / pool.MAX_POOL_QUERY_BYTES
  for (let i = 0; i < limit; i++)
    packets.cachePoolQuery(queries, String(i), text)
  packets.cachePoolQuery(queries, '1')
  packets.cachePoolQuery(queries, 'new', text, '0')
  expect(queries.size).toBe(64)
  expect(queries.has('2')).toBe(false)
  expect(queries.has('0')).toBe(true)
  expect(queries.has('1')).toBe(true)
  runner.teardown()
  expect(queries.size).toBe(0)
})

it('accepts a smaller grant, isolates bad scans and ignores stale messages for the same job', () => {
  const worker = new ScanWorker()
  let capacity: number | undefined
  const helper = new Helper(
    { origin, engine: 'e', room: 'a'.repeat(24) },
    { role: 'join', token, device },
    () => worker as unknown as Worker,
    (next) => {
      capacity = next.peer?.capacity
    }
  )
  try {
    const socket = Socket.latest
    socket.receive({ type: 'paired', token, peer })
    const scan = { type: 'scan', slot: 63, job: -9, range, queryJson }
    socket.receive(scan)
    expect(capacity).toBe(64)
    expect(ScanWorker.posted[0]?.queryJson).toBe(canonical)
    socket.receive({ ...scan, slot: 64 })
    socket.receive({ ...scan, queryJson: '{}' })
    socket.receive({ ...scan, job: 9 })
    expect(ScanWorker.posted).toHaveLength(1)
    expect(worker.terminated).toBe(false)
    socket.receive(scan)
    const [first, second] = ScanWorker.posted
    expect(second?.sessionId).not.toBe(first?.sessionId)
    const progress = { type: 'search:progress', scanned: [64], matches: [] }
    worker.onmessage?.({ data: { ...progress, sessionId: first?.sessionId } })
    worker.onmessage?.({
      data: { type: 'search:done', sessionId: first?.sessionId },
    })
    expect(socket.sent).toHaveLength(0)
    worker.onmessage?.({ data: { ...progress, sessionId: second?.sessionId } })
    expect(JSON.parse(socket.sent[0] ?? '{}')).toMatchObject({
      type: 'progress',
      job: -9,
      to: 64,
    })
  } finally {
    helper.close()
  }
})

it('rejects excessive challenge cost before starting proof of work', async () => {
  const challenge = { challenge: 'abc', bits: 25 }
  Object.assign(globalThis, { fetch: async () => Response.json(challenge) })
  const solve = spyOn(pow, 'solvePow').mockResolvedValue('unused')
  const client = new PoolBoostClient(1, 1, canonical, 0, 1e-9, () => {}, origin)
  try {
    await Bun.sleep(0)
    expect(solve).not.toHaveBeenCalled()
    expect($poolBoostStatus.state.error).toBe('Invalid pool challenge.')
    expect(events.validChallenge({ challenge: 'a'.repeat(257), bits: 1 })).toBe(
      false
    )
    expect(events.validChallenge({ challenge: 'abc', bits: 0 })).toBe(false)
  } finally {
    client.stop()
    solve.mockRestore()
  }
})

const summary = {
  run: 'a'.repeat(36),
  phase: 'completed' as const,
  target: 'Ring',
  tested: 5,
  matches: 0,
  rate: 0,
  seeds: [],
  challenges: [],
}
it('rejects malformed HTTP data before rendering, including nested summaries', async () => {
  Object.assign(globalThis, {
    fetch: async () => Response.json({ volunteers: 1, searches: {} }),
  })
  expect(await fetchPoolStatus(origin)).toBeNull()
  const find = { title: 'Ring', foundAt: 0, summary }
  const room = {
    room: 'a'.repeat(24),
    joinToken: token,
    title: 'Ring',
    helpers: 1024,
    searching: true,
  }
  const snapshot = parseCommunitySnapshot({ searches: [room], finds: [find] })
  expect(snapshot.searches[0]?.helpers).toBe(1024)
  expect(snapshot.finds).toHaveLength(1)
  for (const invalid of [
    { leaders: [null] },
    { history: {} },
    { finds: [{ ...find, summary: { ...summary, seeds: {} } }] },
  ])
    expect(() => parseCommunitySnapshot({ searches: [], ...invalid })).toThrow()
})

it('bounds graph rendering and omits invalid discovery timestamps', () => {
  const history = Array.from({ length: 200_000 }, (_, i) => ({
    at: i * 60_000,
    rate: 1,
  }))
  const graph = renderToStaticMarkup(
    createElement(SpeedGraph, { history, now: 199_999 * 60_000, active: true })
  )
  expect(graph).toContain('Public search speed')
  expect(graph.length).toBeLessThan(10000)
  for (const foundAt of [Number.NaN, Infinity, 8.65e15]) {
    const find = { title: 'Ring', foundAt, summary }
    expect(
      renderToStaticMarkup(createElement(FindRow, { find, now: 0 }))
    ).not.toContain('<time')
  }
})
