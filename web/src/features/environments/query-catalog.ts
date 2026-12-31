import {
  ANY_ENCHANTMENT,
  type ChallengeName,
  type ItemCategory,
  type RequirementKind,
  WANDMAKER_QUESTS,
  type WeaponClass,
} from '../../engine/types'
import {
  armorCurses,
  armorGlyphs,
  challenges,
  items,
  sources,
  weaponCurses,
  weaponEnchantments,
} from '../../shared/game/catalog'
import { FEELINGS, ROOM_TYPES } from '../../shared/game/floor-requirements'

export { ANY_ENCHANTMENT, FEELINGS, ROOM_TYPES, WANDMAKER_QUESTS }

export const ITEM_KINDS: readonly RequirementKind[] = [
  'weapon',
  'melee_weapon',
  'thrown_weapon',
  'armor',
  'wand',
  'ring',
  'trinket',
  'artifact',
]
export const ITEM_SOURCES = sources.map(({ value }) => value)
export const CHALLENGES = challenges.map(({ value }) => value)

interface ItemInfo {
  kind: ItemCategory
  weaponCategory?: WeaponClass
  tier?: number
}

// The shared game asset omits the catalyst from the picker. Rust accepts it
// as an item in a query, but it can never be one of the four trinket offers.
const catalyst = 'trinket_catalyst'
const catalog = new Map<string, ItemInfo>()
for (const item of items) {
  catalog.set(item.id, {
    kind: item.type,
    ...(item.class && { weaponCategory: item.class }),
    ...(item.tier && { tier: item.tier }),
  })
}
catalog.set(catalyst, { kind: 'trinket' })
export const ITEMS: ReadonlyMap<string, ItemInfo> = catalog

interface EffectInfo {
  family: 'weapon' | 'armor' | 'both'
  curse: boolean
}

// Preserve the game journal's order when canonicalizing effect lists.
const effects = new Map<string, EffectInfo>()
function addEffects(
  names: string[],
  family: 'weapon' | 'armor',
  curse: boolean
) {
  for (const name of names) effects.set(name.toLowerCase(), { family, curse })
}
addEffects(weaponEnchantments, 'weapon', false)
addEffects(weaponCurses, 'weapon', true)
addEffects(armorGlyphs, 'armor', false)
addEffects(armorCurses, 'armor', true)
effects.set(ANY_ENCHANTMENT, { family: 'both', curse: false })
export const EFFECTS: ReadonlyMap<string, EffectInfo> = effects

export function isKnownItemId(value: unknown): value is string {
  return typeof value === 'string' && ITEMS.has(value)
}

export function isKnownTrinketId(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    value !== catalyst &&
    ITEMS.get(value)?.kind === 'trinket'
  )
}

export function isKnownChallengeId(value: unknown): value is ChallengeName {
  return (
    typeof value === 'string' && CHALLENGES.includes(value as ChallengeName)
  )
}
