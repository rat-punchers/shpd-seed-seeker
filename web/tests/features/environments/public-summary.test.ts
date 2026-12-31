import { expect, it } from 'bun:test'
import { readSummary } from '../../../scripts/cluster/public-summary'
import { SHPD_VERSION } from '../../../src/engine/constants'
import type {
  CommunitySnapshot,
  Contribution,
  SearchSummary,
} from '../../../src/features/environments/community'
import { PublicBoard, stampPublicSummary } from '../../../worker/board'
import { ClusterLobby } from '../../../worker/lobby'
import { parseUpsertBody } from '../../../worker/lobby-helpers'
import { FakeState, FakeStorage } from './worker-harness'

const room = 'r'.repeat(24)
const row = {
  room,
  joinToken: 'a'.repeat(32),
  shpdVersion: SHPD_VERSION,
  title: 'Ring hunt',
  helpers: 1,
  searching: true,
}
const code = 'AAA-AAA-AAA'
const summary: SearchSummary = {
  run: 'a'.repeat(36),
  item: 'ring_wealth',
  target: 'Ring of Wealth',
  challenges: ['on_diet'],
  tested: 400,
  matches: 2,
  rate: 20,
  seeds: [{ code, trinket: 'mimic_tooth' }],
  phase: 'searching',
}

it('publishes only catalog entries, safe labels and distinct canonical seed codes', () => {
  expect(readSummary(summary)).toMatchObject(summary)
  for (const invalid of [
    { item: 'ring_of_wealth' },
    { item: null },
    { challenges: ['unknown'] },
    { target: '\nRing' },
    { target: 'A\u202eB' },
    { seeds: [{ code, trinket: 'unknown' }] },
    { seeds: [{ code, trinket: 'ring_wealth' }] },
    { seeds: [{ code, trinket: 'trinket_catalyst' }] },
    { seeds: [{ code }, { code }] },
    { seeds: [{ code: 'aaa-aaa-aaa' }] },
    { seeds: [{ code: 'AAAAAAAAA' }] },
  ])
    expect(
      readSummary({ ...summary, ...invalid } as SearchSummary)
    ).toBeUndefined()
  const nested = { code, privateField: 'secret' }
  const clean = readSummary({ ...summary, seeds: [nested] })
  expect(JSON.stringify(clean)).not.toContain('secret')
  expect(clean?.challenges).not.toBe(summary.challenges)
})

it('falls back to relay time for dates that cannot be safely displayed', () => {
  const now = Date.UTC(2026, 4, 1)
  for (const foundAt of [
    -Number.MAX_SAFE_INTEGER,
    -1,
    0,
    1,
    NaN,
    1e300,
    Number.MAX_SAFE_INTEGER,
    now + 60_001,
    now - 50,
  ]) {
    const raw = { ...summary, seeds: [{ code, foundAt }] }
    const clean = readSummary(raw)
    if (!clean) throw new Error('Invalid summary')
    stampPublicSummary(room, clean, raw, 1, now)
    const safe = clean.seeds[0]?.foundAt
    expect(safe).toBe(foundAt === now - 50 ? foundAt : now)
    expect(() => new Date(safe ?? NaN).toISOString()).not.toThrow()
  }
})

it('rejects unbounded helper counts and controls before trimming titles', () => {
  for (const helpers of [-1, 0.1, 1025, 1e300, NaN, Infinity, '5'])
    expect(parseUpsertBody({ ...row, helpers })).toBeNull()
  for (const title of ['\rHunt', 'Hunt\t', 'Hunt\u2066', '\ud800'])
    expect(parseUpsertBody({ ...row, title })).toBeNull()
  for (const helpers of [0, 1024])
    expect(parseUpsertBody({ ...row, helpers })).toBeDefined()
})

it('bounds credit writes and rejects malformed or oversized batches at every endpoint', async () => {
  const board = new PublicBoard(new FakeStorage().sql)
  const lobby = new ClusterLobby(new FakeState())
  const id = 'a'.repeat(16)
  const entry = { id, tested: 1 }
  for (const credits of [
    Array(257).fill(entry),
    [null],
    [{ id: [id], tested: 100 }],
    [{ id: 1234567890123456, tested: 100 }],
    [{ id, tested: 1e300 }],
    [{ id, tested: 0 }],
    [{ id, tested: 1.5 }],
  ]) {
    board.credit(credits as Contribution[])
    for (const path of ['upsert', 'credit', 'remove']) {
      const result = await lobby.fetch(
        new Request(`https://lobby.internal/${path}`, {
          method: 'POST',
          body: JSON.stringify({ ...row, credits }),
        })
      )
      expect(result.status).toBe(400)
    }
  }
  expect(board.snapshot(Date.now()).leaders).toEqual([])
  board.credit(Array(256).fill(entry))
  expect(board.snapshot(Date.now()).leaders).toEqual([{ id, tested: 256 }])
})

it('rebuilds listings, speed history and archived discoveries from validated fields on wake', async () => {
  const state = new FakeState()
  const now = Date.now()
  const other = 's'.repeat(24)
  const damaged = { ...summary, item: 'unknown' }
  const fields = { privateField: 'secret' }
  await state.storage.put('state', {
    entries: {
      [room]: { ...row, ...fields, updatedAt: now, summary: damaged },
      [other]: { ...row, room: other, updatedAt: now, helpers: 1e300 },
      bad: null,
    },
    board: {
      shpdVersion: SHPD_VERSION,
      history: [
        null,
        { at: now, rate: 123, ...fields },
        { at: 1e300, rate: 12 },
      ],
    },
    findTimes: { [room]: [null, 1e300] },
    ownerFindTimes: { invalid: 'bad' },
  })
  const insert = (id: string, raw: string) =>
    state.storage.sql.exec(
      'INSERT INTO community_finds (run,code,discovery) VALUES (?,?,?)',
      id,
      code,
      raw
    )
  const lobby = new ClusterLobby(state)
  insert('bad', '{')
  const archived = {
    title: row.title,
    ...fields,
    foundAt: -Number.MAX_SAFE_INTEGER,
  }
  insert('invalid', JSON.stringify({ ...archived, summary: damaged }))
  insert('good', JSON.stringify({ ...archived, summary }))
  const response = await lobby.fetch(
    new Request('https://lobby.internal/lobby?view=community')
  )
  const view = (await response.json()) as CommunitySnapshot
  expect(view.searches).toHaveLength(1)
  expect(view.searches[0]?.summary).toBeUndefined()
  expect(view.history).toEqual([{ at: now, rate: 123 }])
  expect(view.finds).toHaveLength(1)
  expect(view.finds[0]?.foundAt).toBeGreaterThanOrEqual(now)
  expect(JSON.stringify(view)).not.toContain('secret')
})
