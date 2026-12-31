import type { FloorRequirement, QueryDocument } from '../../engine/types'
import { MAX_DEPTH } from '../query/limits'
import {
  CHALLENGES,
  FEELINGS,
  ITEM_SOURCES,
  ROOM_TYPES,
  WANDMAKER_QUESTS,
} from './query-catalog'
import {
  catalogId,
  check,
  checkQueryLength,
  flag,
  integer,
  list,
  object,
  parseQueryJson,
  QueryError,
} from './query-json-parse'
import { requirements } from './query-req-schema'

export type QueryPolicy = 'pool' | 'cluster'
export type CanonicalQueryResult =
  | { ok: true; queryJson: string }
  | { ok: false; error: string }

// Keep in sync with json_query::QueryDocument and query/encode.ts. Retired
// fields such as fast_mode are only accepted by the offline importer.
const fields = [
  'requirements',
  'max_depth',
  'challenges',
  'floor_requirements',
  'arcane_resin',
  'arcane_resin_filter',
  'auto_apply_trinket',
  'require_blacksmith',
  'exclude_blacksmith_rewards',
  'wandmaker_quest',
]

function orderedIds<T extends string>(
  raw: unknown,
  order: readonly T[],
  max = order.length
) {
  const selected = new Set(
    list(raw ?? [], max).map((id) => catalogId(id, order))
  )
  return order.filter((id) => selected.has(id))
}

function floors(raw: unknown, maxDepth: number) {
  const seen = new Set<number>()
  const result = list(raw, 20).map((entry) => {
    const value = object(entry, ['depth', 'feeling', 'rooms', 'any_rooms'])
    const depth = integer(value.depth, 1, maxDepth)
    check(depth % 5 !== 0 && !seen.has(depth), 'Expected unique regular floors')
    seen.add(depth)
    const floor: FloorRequirement = { depth }
    if (value.feeling !== undefined)
      floor.feeling = catalogId(value.feeling, FEELINGS)
    const rooms = orderedIds(value.rooms, ROOM_TYPES)
    const any = orderedIds(value.any_rooms, ROOM_TYPES)
    check(
      value.feeling !== undefined || rooms.length || any.length,
      'Empty floor filter'
    )
    if (rooms.length) floor.rooms = rooms
    if (any.length) floor.any_rooms = any
    return floor
  })
  return result.sort((a, b) => a.depth - b.depth)
}

function resinFilter(raw: unknown) {
  const value = object(raw, [
    'include_mage_wand',
    'uncursed',
    'max_depth',
    'source',
  ])
  const filter: NonNullable<QueryDocument['arcane_resin_filter']> =
    Object.create(null)
  if (flag(value.include_mage_wand)) filter.include_mage_wand = true
  if (!flag(value.uncursed, true)) filter.uncursed = false
  if (value.max_depth !== undefined)
    filter.max_depth = integer(value.max_depth, 1, MAX_DEPTH)
  if (value.source !== undefined)
    filter.source = catalogId(value.source, ITEM_SOURCES)
  return filter
}

function canonicalDocument(raw: unknown, policy: QueryPolicy): QueryDocument {
  const value = object(parseQueryJson(raw), fields)
  const query: QueryDocument = Object.create(null)
  query.requirements = requirements(value.requirements)
  const depth = integer(value.max_depth ?? MAX_DEPTH, 1, MAX_DEPTH)
  if (depth !== MAX_DEPTH) query.max_depth = depth
  const challenges = orderedIds(value.challenges, CHALLENGES, 32)
  if (challenges.length) query.challenges = challenges
  const floorRequirements = floors(value.floor_requirements ?? [], depth)
  if (floorRequirements.length) query.floor_requirements = floorRequirements
  const resin =
    value.arcane_resin === 'auto'
      ? 'auto'
      : integer(value.arcane_resin ?? 0, 0, 65_535)
  if (resin) query.arcane_resin = resin
  if (value.arcane_resin_filter !== undefined) {
    const filter = resinFilter(value.arcane_resin_filter)
    if (Object.keys(filter).length) query.arcane_resin_filter = filter
  }
  if (flag(value.auto_apply_trinket)) query.auto_apply_trinket = true
  if (flag(value.require_blacksmith)) query.require_blacksmith = true
  if (flag(value.exclude_blacksmith_rewards))
    query.exclude_blacksmith_rewards = true
  if (value.wandmaker_quest !== undefined)
    query.wandmaker_quest = catalogId(value.wandmaker_quest, WANDMAKER_QUESTS)
  check(
    query.requirements.length ||
      (policy === 'cluster' && (resin || floorRequirements.length)),
    'Missing search requirements'
  )
  return query
}

export function canonicalizeQuery(
  raw: unknown,
  policy: QueryPolicy
): CanonicalQueryResult {
  try {
    const queryJson = JSON.stringify(canonicalDocument(raw, policy))
    checkQueryLength(queryJson)
    return { ok: true, queryJson }
  } catch (error) {
    return {
      ok: false,
      error: error instanceof QueryError ? error.message : 'Invalid query JSON',
    }
  }
}

export function canonicalizePoolQuery(raw: unknown): CanonicalQueryResult {
  return canonicalizeQuery(raw, 'pool')
}

export function canonicalizeClusterQuery(raw: unknown): CanonicalQueryResult {
  return canonicalizeQuery(raw, 'cluster')
}
