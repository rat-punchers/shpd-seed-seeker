import { beforeAll, expect, it } from 'bun:test'
import { builtInPresets } from '../src/app/store/presets'
import * as wasm from '../src/engine/pkg/seedfinder.js'
import type { EngineInfo } from '../src/engine/types'
import * as relay from '../src/features/environments/pool-protocol'
import * as wire from '../src/features/environments/protocol'
import * as catalog from '../src/features/environments/query-catalog'
import { parseQueryJson } from '../src/features/environments/query-json-parse'
import { fromQueryJson, toQueryJson } from '../src/features/query/query'
import { RESULT_CAP } from '../src/features/search/coordinator-state'
import { TOTAL_SEEDS } from '../src/features/search/traversal'
import { loadEngine } from './engine/engine'

beforeAll(loadEngine)
const { canonicalizePoolQuery: pool, canonicalizeClusterQuery: cluster } = relay
const sword = { item: 'sword' }
const query = (requirements: unknown[], extra = {}) =>
  JSON.stringify({ requirements, ...extra })
const simple = query([sword])

function roundTrip(raw: string) {
  const result = cluster(raw)
  if (!result.ok) throw new Error(result.error)
  expect(cluster(result.queryJson)).toEqual(result)
  expect(cluster(wasm.encode_query_document(result.queryJson))).toEqual(result)
  expect(cluster(wasm.encode_query_document(raw))).toEqual(result)
  return result.queryJson
}

it('checks the complete catalog and weapon categories against WASM', () => {
  const info: EngineInfo = JSON.parse(wasm.engine_info())
  expect(info.roomTypes).toEqual([...catalog.ROOM_TYPES])
  expect(info.challenges.map((c) => c.name)).toEqual(catalog.CHALLENGES)
  expect(catalog.ITEMS.size).toBe(117)
  expect(catalog.EFFECTS.size).toBe(49)
  for (const [item, { kind, weaponCategory, tier }] of catalog.ITEMS) {
    const category = weaponCategory ? `${weaponCategory}_weapon` : kind
    roundTrip(query([{ item, kind: category }]))
    const top = query([{ item, upgrade: 5 }])
    if (kind === 'artifact' || (kind === 'weapon' && tier === 4)) roundTrip(top)
    else {
      expect(cluster(top).ok).toBe(false)
      expect(() => wasm.encode_query_document(top)).toThrow()
    }
  }
  for (const [effect, { family, curse }] of catalog.EFFECTS) {
    const kind = family === 'both' ? 'armor' : family
    roundTrip(query([{ kind, effect }]))
    const raw = query([{ kind, effect, uncursed: true }])
    if (curse) expect(() => wasm.encode_query_document(raw)).toThrow()
    else roundTrip(raw)
    expect(cluster(raw).ok).toBe(!curse)
  }
  for (const source of catalog.ITEM_SOURCES)
    roundTrip(query([{ ...sword, source }]))
  for (const kind of catalog.ITEM_KINDS)
    if (kind !== 'artifact' && kind !== 'trinket') roundTrip(query([{ kind }]))
  for (const feeling of catalog.FEELINGS)
    roundTrip(query([], { floor_requirements: [{ depth: 1, feeling }] }))
  for (const wandmaker_quest of catalog.WANDMAKER_QUESTS)
    roundTrip(query([sword], { wandmaker_quest }))
  roundTrip(
    query([sword], {
      challenges: catalog.CHALLENGES,
      floor_requirements: [{ depth: 2, rooms: catalog.ROOM_TYPES }],
    })
  )
})

it('accepts the web encoder and normalizes equivalent representations', () => {
  for (const preset of builtInPresets) roundTrip(toQueryJson(preset.query))
  const thrown = { kind: 'thrown_weapon', tier: { exact: 4 }, max_depth: 11 }
  const state = fromQueryJson(query([thrown]))
  const raw = toQueryJson({
    ...state,
    requireBlacksmith: true,
    excludeBlacksmithRewards: true,
    arcaneResin: 'auto',
    arcaneResinFilter: { uncursed: false, includeMageWand: true, maxDepth: 9 },
  })
  expect(relay.validatePoolQuery(raw)).toBeNull()
  roundTrip(raw)
  const floor = { depth: 7, rooms: ['garden', 'crypt', 'garden'] }
  const canonical = roundTrip(
    query([{ any_of: [{ ...sword, effect: ['GRIM', 'blazing', 'Grim'] }] }], {
      max_depth: 24,
      auto_apply_trinket: false,
      challenges: ['badder_bosses', 'on_diet', 'on_diet'],
      floor_requirements: [floor, { depth: 1, feeling: 'none' }],
    })
  )
  expect(canonical).toBe(
    query([{ kind: 'weapon', ...sword, effect: ['blazing', 'grim'] }], {
      challenges: ['on_diet', 'badder_bosses'],
      floor_requirements: [
        { depth: 1, feeling: 'none' },
        { depth: 7, rooms: ['crypt', 'garden'] },
      ],
    })
  )
})

it('rejects duplicate decoded keys, invalid tokens, prototypes, depth and size violations', () => {
  for (const raw of [
    '{"requirements":[],"requirements":[]}',
    '{"requirements":[{"item":"mace","\\u0069tem":"sword"}]}',
    '{"requirements":[{"upgrade":{"exact":2,"exact":1}}]}',
    '{"__proto__":1}',
    '{"\\u0063onstructor":1}',
    '[{"prototype":1}]',
    '"\ud800"',
    '"\\uDFFF"',
    '{"max_depth":null}',
    '[[null]]',
    '\uFEFF{}',
    ' true false',
    '[[[[[[[[[0]]]]]]]]]',
    '{"x":1,}',
    '[0,]',
    '"\\x41"',
    ...'-0 -1 1.0 1e0 24.0 2.4e1 1e-400 01 +2 9007199254740993'.split(' '),
  ])
    expect(() => parseQueryJson(raw)).toThrow()
  expect(parseQueryJson('[[[[[[[[0]]]]]]]]')).toBeArray()
  expect(Object.getPrototypeOf(parseQueryJson('{}'))).toBeNull()
  expect(pool(simple.padEnd(relay.MAX_POOL_QUERY_BYTES)).ok).toBe(true)
  expect(pool(simple.padEnd(relay.MAX_POOL_QUERY_BYTES + 1)).ok).toBe(false)
  // Adding inferred kinds takes this valid input over the output byte limit.
  const rooms = catalog.ROOM_TYPES
  const floor_requirements = Array.from({ length: 18 }, (_, i) => ({
    depth: i + 1 + Math.floor(i / 4),
    rooms,
    any_rooms: rooms,
  }))
  const large = query(Array(64).fill(sword), { floor_requirements })
  expect(large.length).toBeLessThan(relay.MAX_POOL_QUERY_BYTES)
  expect(pool(large).ok).toBe(false)
  expect(() => parseQueryJson(JSON.stringify('é'.repeat(32768)))).toThrow()
  expect(pool({ toString: () => simple }).ok).toBe(false)
  expect(pool('{"requirements":[{"it\\u0065m":"sw\\u006frd"}]}')).toEqual(
    pool(simple)
  )
})

it('rejects unknown IDs and fields at every level', () => {
  const id = 'bXlfcGF5bG9hZA'
  for (const extra of [
    { fast_mode: false },
    { bad: 1 },
    { max_depth: null },
    { challenges: [id] },
    { wandmaker_quest: id },
    { arcane_resin: 65536 },
    { arcane_resin_filter: { source: id } },
    { auto_apply_trinket: 1 },
    { challenges: Array(33).fill('on_diet') },
  ])
    expect(cluster(query([sword], extra)).ok).toBe(false)
  for (const floor of [
    { rooms: [id] },
    { any_rooms: [id] },
    { feeling: id },
    { rooms: Array(96).fill('crypt') },
    {},
    { depth: 5, feeling: 'dark' },
  ])
    expect(
      cluster(query([], { floor_requirements: [{ depth: 3, ...floor }] })).ok
    ).toBe(false)
  for (const key of ['item', 'effect', 'source', 'other', 'kind'])
    expect(pool(query([{ ...sword, [key]: id }])).ok).toBe(false)
})

it('validates field combinations, group constraints and generation ceilings', () => {
  const ring = { kind: 'ring', identity_group: 1 }
  const sum = (at_least: number) => ({
    ...ring,
    level_sum: { group: 1, at_least },
  })
  const wand = { kind: 'wand' }
  const trinket = { item: 'mimic_tooth', trinket_transmutations: 13 }
  const weapon = { kind: 'weapon' }
  for (const row of [
    { ...sword, kind: 'thrown_weapon' },
    { ...sword, effect: 'thorns' },
    { ...sword, effect: ['any_enchantment'] },
    { ...sword, effect: ['annoying'], uncursed: true },
    { ...sword, tier: { exact: 3 } },
    { ...weapon, tier: { at_least: 2 } },
    { ...weapon, tier: { at_most: 3 }, upgrade: 5 },
    { ...wand, upgrade: 0 },
    { ...wand, upgrade: { at_least: 5 } },
    { ...trinket, select_trinket: true },
    { ...trinket, trinket_transmutations: 14 },
    { item: 'dried_rose', artifact_transmutations: 11 },
    { ...sword, select_trinket: true },
    { ...sword, exclude_resin: true },
    { ...wand, exclude_resin: true, blanket: true },
    { ...wand, allow_extra_copies: true, identity_group: 1 },
    { ...ring, blanket: true },
    { ...sum(2), kind: 'wand' },
    { any_of: [sum(2), wand] },
    { any_of: [sum(2)] },
    { any_of: [{ any_of: [sword] }] },
    { any_of: [wand, { ...wand, blanket: true }] },
    { any_of: [wand], kind: 'wand' },
  ])
    expect(cluster(query([sword, row])).ok).toBe(false)
  for (const rows of [
    [sum(9), sum(9)],
    [sum(2), sum(3)],
    [ring, { ...wand, identity_group: 1 }],
    [
      { ...ring, upgrade: 1 },
      { ...ring, uncursed: true },
    ],
    [{ any_of: [ring, wand] }, sum(2)],
    [{ any_of: Array(64).fill(wand) }, sword],
  ])
    expect(cluster(query(rows)).ok).toBe(false)
  const mixed = { ...sword, effect: ['annoying', 'grim'], uncursed: true }
  roundTrip(query([sum(8), sum(8), trinket, mixed]))
  roundTrip(query([{ any_of: [ring, wand] }, ring]))
  const high = query([{ ...ring, identity_group: 255 }])
  expect(pool(high).ok).toBe(true)
  new wasm.SearchSession(high, 0, 1).free()
})

it('allows floor-only and active resin-only queries on clusters', () => {
  for (const extra of [
    { floor_requirements: [{ depth: 3, feeling: 'water' }] },
    { arcane_resin: 65535 },
    { arcane_resin: 'auto' },
  ]) {
    const raw = query([], extra)
    expect(pool(raw).ok).toBe(false)
    roundTrip(raw)
    expect(cluster(query([{ ...sword, blanket: true }], extra)).ok).toBe(false)
  }
  const empty = query([], { arcane_resin_filter: { uncursed: false } })
  expect(cluster(empty).ok).toBe(false)
})

it('normalizes labels and checks peer IDs', () => {
  expect(wire.validLabel(' e\u0301 ', 1)).toBe(true)
  expect(wire.validLabel('  e\u0301  ', 1)).toBe(false)
  expect(wire.validLabel('  e\u0301  ', 2)).toBe(true)
  expect(wire.validLabel('   ', 12)).toBe(false)
  for (const c of '\n\u2028\u2029\u061C\u202E\u2069\u200B\ud800')
    expect(wire.validLabel(`a${c}`, 12)).toBe(false)
  expect(wire.validPeerId('A.-_0')).toBe(true)
  expect(wire.validPeerId('x'.repeat(64))).toBe(true)
  for (const bad of ['', null, 'x'.repeat(65), 'a b', 'a/b', 'é'])
    expect(wire.validPeerId(bad)).toBe(false)
})

it('validates canonical codes and ordered, bounded report prefixes', () => {
  const match = (value: number) => ({
    code: wire.seedToCode(value),
    value,
    selectedTrinket: null,
  })
  for (const n of [0, 25, 26, 4567890123, TOTAL_SEEDS - 1])
    expect(wasm.valid_search_match(wire.seedToCode(n), n, null)).toBe(true)
  const selected = (selectedTrinket?: string) =>
    wire.parseMatch({ ...match(0), selectedTrinket }, 0, 1)
  for (const id of ['sword', 'trinket_catalyst', 'unknown', undefined])
    expect(selected(id)).toBeUndefined()
  expect(selected('mimic_tooth')).toBeDefined()
  expect(wire.parseMatch({ ...match(0), value: 1 }, 0, 2)).toBeUndefined()
  const report = {
    type: 'progress' as const,
    job: -1,
    from: 0,
    to: wire.MAX_RANGE_SEEDS,
    matches: [match(0), match(1)],
  }
  expect(wire.parseReport(report)).toEqual(report)
  expect(
    wire.parseReport({ ...report, to: wire.MAX_RANGE_SEEDS + 1 })
  ).toBeUndefined()
  for (const matches of [
    [match(1), match(0)],
    [match(0), match(0)],
    [match(wire.MAX_RANGE_SEEDS)],
    Array.from({ length: RESULT_CAP + 1 }, (_, i) => match(i)),
  ])
    expect(wire.parseReport({ ...report, matches })).toBeUndefined()
  const lease = { type: 'done', jobId: 'a', leaseId: 1, elapsedMs: 10 }
  const done = { ...report, ...lease, to: 2 }
  expect(relay.validPoolDone(done)).not.toBeNull()
  expect(
    relay.validPoolDone({ ...done, matches: [match(1), match(0)] })
  ).toBeNull()
})
