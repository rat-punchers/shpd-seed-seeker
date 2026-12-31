import { expect, it, spyOn } from 'bun:test'
import { Hub } from '../../../scripts/cluster/hub'
import { SHPD_VERSION } from '../../../src/engine/constants'
import * as community from '../../../src/features/environments/community'
import * as proto from '../../../src/features/environments/protocol'
import { mergeFinds } from '../../../src/features/environments/use-community'
import * as boardMod from '../../../worker/board'
import { ClusterLobby, handleWorkerRequest } from '../../../worker/index'
import { makeAdapter, pushLobbyUpdate } from '../../../worker/room-helpers'
import * as h from './worker-harness'

type Snapshot = community.CommunitySnapshot
const { DAY, MAX_PUBLIC_RATE } = community
const { CREDIT_WINDOW_MS, MAX_FINDS, MAX_SCORES, PublicBoard } = boardMod

const id = 'f'.repeat(16)
const summary: community.SearchSummary = {
  run: 'a'.repeat(36),
  target: 'Early ring',
  challenges: [],
  phase: 'completed',
  rate: 12,
  tested: 30,
  matches: 1,
  seeds: [{ code: 'AAA-AAA-AAA' }],
}
const listing = {
  title: 'Any ring',
  shpdVersion: SHPD_VERSION,
  summary,
  room: 'r'.repeat(24),
  joinToken: 'z'.repeat(32),
  helpers: 0,
  searching: false,
}

async function read(lobby: ClusterLobby) {
  const res = await lobby.fetch(
    new Request('https://lobby.internal/lobby?view=community')
  )
  return (await res.json()) as Snapshot
}

it('keeps finds on restart and clears only finds on patch, minor and major upgrades', () => {
  const { sql } = new h.FakeStorage()
  let board = new PublicBoard(sql, '4.0.4')
  const restart = (version: string) => {
    const previous = board.data
    board = new PublicBoard(sql, version)
    board.restore(previous)
  }
  board.credit([{ id, tested: 500 }])
  board.remember(listing, DAY)
  restart('4.0.4')
  expect(board.snapshot(90 * DAY).finds).toHaveLength(1)
  board.credit([{ id, tested: 42 }])
  for (const version of ['4.0.5', '4.1.0', '5.0.0']) {
    restart(version)
    const { finds, leaders, shpdVersion } = board.snapshot(100 * DAY)
    expect(shpdVersion).toBe(version)
    expect(finds).toEqual([])
    expect(leaders).toEqual([{ id, tested: 542 }])
    board.remember(listing, 100 * DAY)
    expect(board.snapshot(100 * DAY).finds).toHaveLength(1)
  }
})

it('migrates the previous 4.0 archive only to its original 4.0.4 patch', async () => {
  const state = new h.FakeState()
  const saved = { series: '4.0', history: [] }
  const board = new PublicBoard(state.storage.sql, '4.0.4')
  board.remember(listing, DAY)
  board.credit([{ id, tested: 123 }])
  await state.storage.put('state', { entries: {}, board: saved })
  const current = await read(new ClusterLobby(state))
  expect(current.finds).toHaveLength(SHPD_VERSION === '4.0.4' ? 1 : 0)
  expect(state.storage.data.get('state')).toMatchObject({
    board: { shpdVersion: SHPD_VERSION },
  })
  const upgraded = new PublicBoard(state.storage.sql, '4.0.5')
  expect(upgraded.restore(saved)).toBe(false)
  expect(upgraded.snapshot(DAY).finds).toEqual([])
  expect(upgraded.snapshot(DAY).leaders).toEqual([{ id, tested: 123 }])
})

it('imports each remaining legacy total and discovery only once, then retires the old keys', async () => {
  const board = {
    day: 0,
    history: [],
    totals: { [id]: 17 },
    finds: [{ title: listing.title, summary, foundAt: DAY }],
  }
  for (const packed of [false, true]) {
    const state = new h.FakeState()
    if (packed) await state.storage.put('state', { entries: {}, board })
    else {
      await state.storage.put('board', board)
      await state.storage.put('entries', {})
    }
    const check = new PublicBoard(state.storage.sql, '4.0.4')
    check.restore(board)
    check.restore(board)
    expect(check.snapshot(DAY).leaders).toEqual([{ id, tested: 17 }])
    for (let i = 0; i < 2; i++) {
      const snapshot = await read(new ClusterLobby(state))
      expect(snapshot.leaders).toEqual([{ id, tested: 17 }])
      expect(snapshot.finds).toHaveLength(SHPD_VERSION === '4.0.4' ? 1 : 0)
      expect(snapshot.shpdVersion).toBe(SHPD_VERSION)
    }
    expect(state.storage.data.has('entries')).toBe(false)
    expect(state.storage.data.has('board')).toBe(false)
  }
})

it('prevents a hibernated room from the previous patch from restoring stale finds', async () => {
  const { env, lobbyState } = h.makeWorkerHarness()
  const stale = new PublicBoard(lobbyState.storage.sql, '4.0.3')
  stale.credit([{ id, tested: 51 }])
  stale.remember(listing, Date.now())
  await lobbyState.storage.put('state', {
    entries: { [listing.room]: { ...listing, updatedAt: Date.now() } },
    board: stale.data,
  })
  const hub = new Hub(h.WASM_HASH, 'native/0.25.3/4.0.3')
  const host = makeAdapter(new h.FakeCfSocket())
  const send = (d: object) => hub.receive(host, JSON.stringify(d))
  send({
    type: 'hello',
    version: proto.VERSION,
    engine: h.WASM_HASH,
    ...proto.claimHost(hub.hostToken),
  })
  send({ type: 'community', enabled: true, listed: true, title: 'Old room' })
  send({ type: 'community', enabled: true, summary })
  const restored = Hub.restore(hub.snapshot())
  restored.attach({ kind: 'host' }, host)
  expect(restored.lobbyListing()?.summary).toBeDefined()
  await pushLobbyUpdate(env, listing.room, restored, true)
  const snapshot = await read(new ClusterLobby(lobbyState))
  expect(snapshot.searches).toEqual([])
  expect(snapshot.finds).toEqual([])
  expect(snapshot.leaders).toEqual([{ id, tested: 51 }])
})

it('keeps credit below the top 50 even with over 512 profiles', () => {
  const { sql } = new h.FakeStorage()
  const board = new PublicBoard(sql)
  board.credit([{ id, tested: 1 }])
  const credits = Array.from({ length: 520 }, (_, i) => ({
    id: i.toString(16).padStart(16, '0'),
    tested: i + 2,
  }))
  for (let i = 0; i < credits.length; i += 256)
    board.credit(credits.slice(i, i + 256))
  expect(board.snapshot(DAY).leaders).toHaveLength(50)
  expect(board.snapshot(DAY).leaders.some((row) => row.id === id)).toBe(false)
  const restored = new PublicBoard(sql)
  restored.credit([{ id, tested: 800 }])
  expect(restored.snapshot(2 * DAY).leaders[0]).toEqual({ id, tested: 801 })
})

it('pages past 30 discoveries without gaps, duplicated rows or private room data', async () => {
  const { env, lobby } = h.makeWorkerHarness()
  const start = Date.now()
  const clock = spyOn(Date, 'now').mockReturnValue(start)
  try {
    const publish = async (n: number) => {
      clock.mockReturnValue(start + n * 15_000)
      const body = JSON.stringify({
        ...listing,
        title: `Run ${n}`,
        summary: { ...summary, run: n.toString(16).padStart(36, '0') },
      })
      const r = await lobby.fetch(
        new Request('https://lobby.internal/upsert', { method: 'POST', body })
      )
      expect(r.ok).toBe(true)
    }
    const page = async (q = '') => {
      const url = `${h.ORIGIN}${proto.LOBBY_PATH}?view=community${q}`
      return (await (
        await handleWorkerRequest(new Request(url), env)
      ).json()) as Snapshot
    }
    for (let n = 1; n <= 35; n++) await publish(n)
    const latest = await page()
    expect(latest.finds).toHaveLength(30)
    expect(latest.finds[0]?.title).toBe('Run 35')
    expect(latest.before).toBeDefined()
    await publish(36)
    const older = await page(`&before=${latest.before}`)
    expect(older.finds.map((f) => f.title)).toEqual([
      'Run 5',
      'Run 4',
      'Run 3',
      'Run 2',
      'Run 1',
    ])
    expect(older.before).toBeUndefined()
    const merged = mergeFinds(latest, older, latest.before)
    const refreshed = mergeFinds(merged, await page())
    expect(refreshed.finds).toHaveLength(36)
    expect(new Set(refreshed.finds.map((f) => f.id)).size).toBe(36)
    expect(refreshed.before).toBeUndefined()
    const text = JSON.stringify(refreshed.finds)
    expect(text).not.toContain(listing.room)
    expect(text).not.toContain(listing.joinToken)
    const reset = {
      ...latest,
      shpdVersion: '4.0.5',
      finds: [],
      before: undefined,
    }
    const old = { ...refreshed, shpdVersion: '4.0.4' }
    expect(mergeFinds(old, reset).finds).toEqual([])
    const prev = { ...latest, shpdVersion: '4.0.4' }
    expect(mergeFinds(prev, reset, latest.before).finds).toEqual([])
  } finally {
    clock.mockRestore()
  }
})

it('partitions the lobby cache by the deployed game patch, ignoring caller input', async () => {
  const { env } = h.makeWorkerHarness()
  const original = Object.getOwnPropertyDescriptor(globalThis, 'caches')
  const keys: string[] = []
  const cache = {
    async match(k: Request) {
      keys.push(k.url)
    },
    async put() {},
  }
  Object.defineProperty(globalThis, 'caches', {
    configurable: true,
    value: { default: cache },
  })
  try {
    for (const q of ['', '?view=community&before=5&shpdVersion=4.0.3'])
      await handleWorkerRequest(
        new Request(h.ORIGIN + proto.LOBBY_PATH + q),
        env
      )
    expect(keys).toHaveLength(2)
    for (const k of keys) {
      const vs = new URL(k).searchParams.getAll('shpdVersion')
      expect(vs).toEqual([SHPD_VERSION])
    }
    expect(new URL(keys[1] ?? '').searchParams.get('before')).toBe('5')
  } finally {
    if (original) Object.defineProperty(globalThis, 'caches', original)
    else Reflect.deleteProperty(globalThis, 'caches')
  }
})

it('caps 5m rolling credits, finds/scores tables, sample rate, and expiresAt oldest sample', () => {
  const { sql } = new h.FakeStorage()
  const queries: string[] = []
  const orig = sql.exec.bind(sql)
  sql.exec = <T>(q: string, ...p: (number | string)[]) => {
    queries.push(q)
    return orig<T>(q, ...p)
  }
  const count = (t: string) =>
    sql.exec<{ n: number }>(`SELECT COUNT(*) AS n FROM ${t}`).toArray()[0]?.n
  const board = new PublicBoard(sql)
  const t0 = 10_000_000
  board.credit([{ id, tested: 60_000_000 }], t0)
  board.credit([{ id, tested: 60_000_000 }], t0 + 1_000)
  expect(board.snapshot(t0 + 1_000).leaders[0]?.tested).toBeLessThanOrEqual(
    75_250_000
  )
  const t1 = t0 + CREDIT_WINDOW_MS + 1_000
  board.credit([{ id, tested: 10_000_000 }], t1)
  expect(board.snapshot(t1).leaders[0]?.tested).toBeGreaterThan(80_000_000)
  const maxSum = { ...summary, rate: MAX_PUBLIC_RATE }
  const row = { ...listing, searching: true, updatedAt: t0, summary: maxSum }
  board.sample([row], t0)
  board.sample([row], t0 + 120_000)
  expect(board.expiresAt()).toBe(Math.floor(t0 / 60_000) * 60_000 + 3_600_000)
  expect(board.snapshot(t0).history.at(-1)?.rate).toBe(MAX_PUBLIC_RATE)
  for (let i = 0; i < MAX_FINDS + 10; i++) {
    const s = { ...summary, run: i.toString(16).padStart(36, '0') }
    board.remember({ title: `F${i}`, summary: s }, t0 + i)
  }
  expect(queries.some((q) => q.includes('OFFSET'))).toBe(false)
  expect(count('community_finds')).toBe(MAX_FINDS)
  const batch = Array.from({ length: MAX_SCORES + 120 }, (_, i) => ({
    id: (i + 1).toString(16).padStart(16, '0'),
    tested: i + 1,
  }))
  for (let i = 0; i < batch.length; i += 256)
    board.credit(batch.slice(i, i + 256), t0 + CREDIT_WINDOW_MS * 2)
  expect(count('community_scores')).toBeLessThanOrEqual(MAX_SCORES)
})
