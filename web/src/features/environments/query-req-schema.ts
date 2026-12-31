import type {
  ItemCategory,
  RequirementDocument,
  RequirementEntryDocument,
  RequirementKind,
} from '../../engine/types'
import { kindFamily } from '../../shared/game/catalog'
import { MAX_DEPTH, TRINKET_TRANSMUTATION_MAX } from '../query/limits'
import {
  ANY_ENCHANTMENT,
  EFFECTS,
  ITEM_KINDS,
  ITEM_SOURCES,
  ITEMS,
  isKnownItemId,
} from './query-catalog'
import {
  catalogId,
  check,
  flag,
  integer,
  list,
  object,
} from './query-json-parse'

export const MAX_POOL_REQUIREMENTS = 64
const fields = [
  'kind',
  'item',
  'tier',
  'upgrade',
  'effect',
  'source',
  'max_depth',
  'uncursed',
  'select_trinket',
  'allow_extra_copies',
  'exclude_resin',
  'blanket',
  'trinket_transmutations',
  'artifact_transmutations',
  'identity_group',
  'level_sum',
]
type Row = RequirementDocument & { kind: RequirementKind }

function tier(raw: unknown) {
  const value = object(raw, ['exact', 'at_least', 'at_most'])
  check(Object.keys(value).length === 1, 'Expected one tier bound')
  if (value.exact !== undefined) return { exact: integer(value.exact, 2, 5) }
  if (value.at_least !== undefined)
    return { at_least: integer(value.at_least, 3, 4) }
  return { at_most: integer(value.at_most, 3, 4) }
}

function upgrade(raw: unknown, ceiling: number) {
  if (typeof raw === 'number') return integer(raw, 1, ceiling)
  const value = object(raw, ['exact', 'at_least'])
  check(Object.keys(value).length === 1, 'Expected one upgrade bound')
  if (value.exact !== undefined) return integer(value.exact, 1, ceiling)
  return { at_least: integer(value.at_least, 0, ceiling) }
}

function effect(raw: unknown, kind: ItemCategory, uncursed: boolean) {
  check(kind === 'weapon' || kind === 'armor', 'Invalid effect family')
  const names = new Set<string>()
  for (const entry of Array.isArray(raw) ? list(raw, 32, 1) : [raw]) {
    // Rust matches ASCII case only. Unicode case folding would widen the catalog.
    check(typeof entry === 'string' && /^[a-zA-Z_-]+$/.test(entry))
    const id = entry.toLowerCase()
    if (id === ANY_ENCHANTMENT && typeof raw === 'string') return id
    check(EFFECTS.get(id)?.family === kind, 'Unknown or incompatible effect')
    names.add(id)
  }
  const ordered: string[] = []
  let allEnchantments = true
  let hasEnchantment = false
  for (const [id, info] of EFFECTS) {
    if (info.family !== kind) continue
    if (names.has(id)) {
      ordered.push(id)
      if (!info.curse) hasEnchantment = true
      else allEnchantments = false
    } else if (!info.curse) allEnchantments = false
  }
  check(!uncursed || hasEnchantment, 'Uncursed item cannot require a curse')
  if (allEnchantments) return ANY_ENCHANTMENT
  return ordered.length === 1 ? ordered[0] : ordered
}

function requirement(raw: unknown, alternative: boolean): Row {
  const value = object(raw, fields)
  const item = value.item
  check(item === undefined || isKnownItemId(item), 'Unknown item')
  const info = item === undefined ? undefined : ITEMS.get(item)
  const kind = catalogId(value.kind ?? info?.kind, ITEM_KINDS)
  const family = kindFamily(kind)
  if (info) {
    check(
      info.kind === family &&
        (kind === family || kind === `${info.weaponCategory}_weapon`),
      'Incompatible item kind'
    )
  } else check(family !== 'trinket' && family !== 'artifact', 'Missing item')

  const row: Row = Object.create(null)
  row.kind = kind
  if (item !== undefined) row.item = item
  let reachesFour = !info || info.tier === 4
  if (value.tier !== undefined && value.tier !== 'any') {
    check(
      !info && (family === 'weapon' || family === 'armor'),
      'Invalid tier filter'
    )
    const bound = tier(value.tier)
    row.tier = bound
    reachesFour = Object.hasOwn(bound, 'exact')
      ? bound.exact === 4
      : !Object.hasOwn(bound, 'at_most') || bound.at_most === 4
  }
  if (value.upgrade !== undefined && value.upgrade !== 'any') {
    const extra = family === 'artifact' || (family === 'weapon' && reachesFour)
    row.upgrade = upgrade(
      value.upgrade,
      family === 'trinket' ? 0 : extra ? 5 : 4
    )
  }
  if (flag(value.uncursed)) row.uncursed = true
  if (value.effect !== undefined)
    row.effect = effect(value.effect, family, !!row.uncursed)
  if (value.source !== undefined)
    row.source = catalogId(value.source, ITEM_SOURCES)
  if (value.max_depth !== undefined)
    row.max_depth = integer(value.max_depth, 1, MAX_DEPTH)

  if (flag(value.blanket)) row.blanket = true
  if (flag(value.select_trinket)) {
    check(family === 'trinket' && !row.blanket, 'Invalid trinket selection')
    row.select_trinket = true
  }
  const trinket = integer(
    value.trinket_transmutations ?? 0,
    0,
    TRINKET_TRANSMUTATION_MAX
  )
  const artifact = integer(value.artifact_transmutations ?? 0, 0, 10)
  if (trinket) {
    check(
      family === 'trinket' && !row.select_trinket,
      'Invalid trinket transmutations'
    )
    row.trinket_transmutations = trinket
  }
  if (artifact) {
    check(family === 'artifact', 'Invalid artifact transmutations')
    row.artifact_transmutations = artifact
  }
  if (value.identity_group !== undefined) {
    check(!row.blanket, 'Blanket cannot join a stack')
    row.identity_group = integer(value.identity_group, 1, 255)
  }
  if (value.level_sum !== undefined) {
    check(family === 'ring' && !row.blanket, 'Invalid level sum')
    const sum = object(value.level_sum, ['group', 'at_least'])
    row.level_sum = {
      group: integer(sum.group, 1, 255),
      at_least: integer(sum.at_least, 1, 255),
    }
  }
  if (flag(value.allow_extra_copies)) {
    check(
      family === 'wand' && !row.blanket && !row.identity_group && !alternative,
      'Expected standalone wand'
    )
    row.allow_extra_copies = true
  }
  if (flag(value.exclude_resin)) {
    check(family === 'wand' && !row.blanket, 'Invalid resin exclusion')
    row.exclude_resin = true
  }
  return row
}

// A stack has one constrained slot. For a label shared by only some alternatives,
// that slot decides whether the stack exists and counts even when bare.
function validateGroups(slots: Row[][]) {
  const stacks = new Map<number, { slot: Row[]; row: Row }[]>()
  const totals = new Map<
    number,
    { minimum: number; capacity: number; members: number }
  >()
  for (const slot of slots) {
    for (const row of slot) {
      if (row.identity_group) {
        const members = stacks.get(row.identity_group) ?? []
        members.push({ slot, row })
        stacks.set(row.identity_group, members)
      }
      if (row.level_sum) {
        const { group, at_least } = row.level_sum
        const total = totals.get(group) ?? {
          minimum: at_least,
          capacity: 0,
          members: 0,
        }
        check(total.minimum === at_least, 'Inconsistent level sum')
        total.capacity += typeof row.upgrade === 'number' ? row.upgrade + 1 : 5
        total.members++
        totals.set(group, total)
      }
    }
  }
  for (const { minimum, capacity, members } of totals.values()) {
    // Only the Imp prize can contribute more than three ring levels.
    check(
      minimum <= Math.min(capacity, 5 + 3 * (members - 1)),
      'Unattainable level sum'
    )
  }
  for (const [id, members] of stacks) {
    const gated = members.some(({ slot }) =>
      slot.some((row) => row.identity_group !== id)
    )
    const anchors = new Set<Row[]>()
    const kinds = new Set<ItemCategory>()
    for (const { row, slot } of members) {
      const family = kindFamily(row.kind)
      kinds.add(family)
      if (
        row.item ||
        row.kind !== family ||
        row.tier ||
        row.upgrade ||
        row.effect ||
        row.uncursed ||
        row.exclude_resin ||
        row.source ||
        (gated && (slot.length > 1 || row.level_sum))
      )
        anchors.add(slot)
    }
    check(kinds.size === 1 && anchors.size <= 1, 'Inconsistent identity group')
  }
}

export function requirements(raw: unknown): RequirementEntryDocument[] {
  let count = 0
  const slots = list(raw, MAX_POOL_REQUIREMENTS).map((entry) => {
    const value = object(entry)
    if (value.any_of !== undefined)
      check(Object.keys(value).length === 1, 'Invalid any_of')
    const members =
      value.any_of === undefined
        ? [value]
        : list(value.any_of, MAX_POOL_REQUIREMENTS, 1)
    count += members.length
    check(count <= MAX_POOL_REQUIREMENTS, 'Too many requirements')
    const slot = members.map((member) =>
      requirement(member, members.length > 1)
    )
    if (value.any_of !== undefined)
      check(!slot.some((row) => row.level_sum), 'Level sum inside any_of')
    check(
      slot.every((row) => row.blanket === slot[0]?.blanket),
      'Mixed blanket alternatives'
    )
    return slot
  })
  check(
    !slots.length || slots.some(([row]) => !row?.blanket),
    'Expected a non-blanket requirement'
  )
  validateGroups(slots)
  return slots.map((slot) =>
    slot.length === 1 && slot[0] ? slot[0] : { any_of: slot }
  )
}
