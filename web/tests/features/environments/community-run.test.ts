import { afterEach, beforeEach, expect, it, jest, spyOn } from 'bun:test'
import { readSummary } from '../../../scripts/cluster/public-summary'
import {
  roomHelpers,
  type SearchSummary,
} from '../../../src/features/environments/community'
import {
  CommunityRun,
  GUILD_RETRY_MS,
} from '../../../src/features/environments/community-run'
import { controller } from '../../../src/features/environments/controller'
import { CLIENT_WARMUP_MS } from '../../../src/features/environments/pool-boost'
import * as pow from '../../../src/features/environments/pool-pow'
import type {
  HostRequest,
  PublicSearchListing,
} from '../../../src/features/environments/protocol'
import {
  resetResultsTabs,
  tabSearch,
  updateTabSearch,
} from '../../../src/features/search/tabs'

class PoolSocket extends EventTarget {
  static readonly OPEN = 1
  static opened: PoolSocket[] = []
  readyState = 1
  sent: Array<Record<string, unknown>> = []
  constructor() {
    super()
    PoolSocket.opened.push(this)
  }
  send(data: string) {
    if (data !== 'ping') this.sent.push(JSON.parse(data))
  }
  close() {
    this.readyState = 3
  }
  receive(msg: object) {
    const data = JSON.stringify(msg)
    this.dispatchEvent(new MessageEvent('message', { data }))
  }
  drop() {
    this.close()
    this.dispatchEvent(new Event('close'))
  }
}

const queryJson = '{"requirements":[{"kind":"ring","item":"ring_wealth"}]}'
const invite = { token: 'b'.repeat(32) }
const original = controller.state
const saved = { WebSocket: globalThis.WebSocket, fetch: globalThis.fetch }
const room = (listed: boolean) =>
  controller.set({
    status: 'online',
    cloud: true,
    room: 'r'.repeat(24),
    local: true,
    peers: [],
    community: { invite, listed, title: 'Ring hunt' },
  })
let now = 0
let published: SearchSummary[] = []
let spies: Array<{ mockRestore(): void }> = []
let run: CommunityRun

const setUrl = (url: string) =>
  (
    window as unknown as { happyDOM?: { setURL: (u: string) => void } }
  ).happyDOM?.setURL(url)

beforeEach(() => {
  setUrl('https://example.test/')
  jest.useFakeTimers()
  now = 1_000
  published = []
  PoolSocket.opened = []
  Object.assign(globalThis, {
    WebSocket: PoolSocket,
    fetch: async () => ({
      ok: true,
      json: async () => ({ challenge: 'test', bits: 1 }),
    }),
  })
  spies = [
    spyOn(performance, 'now').mockImplementation(() => now),
    spyOn(pow, 'solvePow').mockResolvedValue('nonce'),
    spyOn(controller, 'send').mockImplementation((msg: HostRequest) => {
      if (msg.type === 'community' && msg.summary)
        published.push(structuredClone(msg.summary))
    }),
  ]
  resetResultsTabs()
  // Already found one seed here, well before the room was listed.
  updateTabSearch(1, (s) => ({
    ...s,
    sessionId: 7,
    state: 'running',
    rate: 1_000,
    matches: [{ value: 1, code: 'AAA-AAA-AAB', selectedTrinket: null }],
  }))
  run = new CommunityRun(
    { tab: 1, sessionId: 7, queryJson, probability: 1e-10 },
    () => {}
  )
})
afterEach(() => {
  run.publish('paused')
  for (const spy of spies) spy.mockRestore()
  jest.useRealTimers()
  Object.assign(globalThis, saved)
  controller.set(original)
  resetResultsTabs()
})

/** Advances time as the room's half-second tick would. */
async function pass(ms: number) {
  now += ms
  jest.advanceTimersByTime(ms)
  const rate = run.publish('searching')
  for (let i = 0; i < 20; i++) await Promise.resolve()
  return rate
}

async function joined() {
  await pass(0)
  await pass(CLIENT_WARMUP_MS)
  const ws = PoolSocket.opened.at(-1)
  if (!ws) throw new Error('Expected a pool socket')
  ws.dispatchEvent(new Event('open'))
  ws.receive({ type: 'accepted', jobId: 'job', volunteers: 3 })
  return ws
}

const batch = (leaseId: number) => ({
  type: 'batch',
  jobId: 'job',
  leaseId,
  tested: 210_000,
  helpers: 2,
  rate: 7_000,
  matches: [],
})

it('never submits a private or link-only room to the Seed Guild', async () => {
  room(false)
  await pass(0)
  await pass(CLIENT_WARMUP_MS)
  await pass(GUILD_RETRY_MS)
  expect(PoolSocket.opened).toHaveLength(0)
})

it('adds Seed Guild work to a listed room and withdraws when it is unlisted', async () => {
  room(true)
  const ws = await joined()
  expect(ws.sent[0]).toMatchObject({ type: 'submit', probability: 1e-10 })
  for (let i = 1; i <= 4; i++) {
    now += 30_000
    ws.receive(batch(i))
    expect(await pass(0)).toBeCloseTo(7_000, 5)
  }
  const search = tabSearch(1)
  expect(search?.tested).toBe(840_000)
  expect(search?.matches).toHaveLength(1)
  expect(search?.rate).toBeCloseTo(8_000, 5)
  const card = published.at(-1)
  expect(card).toMatchObject({ guild: 2, rate: 7_000 })
  expect(readSummary(card)?.guild).toBe(2)
  expect(
    roomHelpers({ helpers: 1, summary: card } as PublicSearchListing)
  ).toBe(3)

  room(false)
  await pass(500)
  expect(ws.sent.at(-1)).toEqual({ type: 'withdraw', jobId: 'job' })
  expect(tabSearch(1)?.rate).toBeCloseTo(1_000, 5)
})

it('submits again from another start after the pool drops the search', async () => {
  room(true)
  const first = await joined()
  first.drop()
  await pass(500)
  await pass(GUILD_RETRY_MS - 1)
  expect(PoolSocket.opened).toHaveLength(1)
  await pass(1)
  const second = await joined()
  expect(PoolSocket.opened).toHaveLength(2)
  expect(second.sent[0]?.startSeed).not.toBe(first.sent[0]?.startSeed)
})

it('drops an implausible Seed Guild count but keeps the rest of the card', () => {
  const card: SearchSummary = {
    run: 'a'.repeat(36),
    target: 'Ring',
    challenges: [],
    tested: 10,
    rate: 1,
    matches: 0,
    seeds: [],
    phase: 'searching',
  }
  for (const guild of [-1, 1.5, 2_001, '3'])
    expect(readSummary({ ...card, guild } as SearchSummary)).toEqual(
      readSummary(card) as SearchSummary
    )
})
