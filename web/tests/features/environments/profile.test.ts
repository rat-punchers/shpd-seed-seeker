import { expect, it } from 'bun:test'
import characterSprites from '../../../src/art/character-sprites.json'
import {
  alias,
  characterIndex,
} from '../../../src/features/environments/profile'
import {
  CHARACTERS,
  TONES,
  TRAITS,
} from '../../../src/features/environments/profile-names'

it('generates deterministic two-adjective SHPD character aliases from helper ids', () => {
  const id = '2c0b00000000a016'
  const name = alias(id)
  expect(name).toBe(alias(id))
  const [trait, tone, ...rest] = name.split(' ')
  expect(TRAITS).toContain(trait ?? '')
  expect(TONES).toContain(tone ?? '')
  expect(rest.join(' ')).toBe(CHARACTERS[characterIndex(id)] ?? '')
  expect(alias('')).toBeTruthy()
})

it('packs an in-bounds sprite rect for every SHPD character in order', () => {
  expect(characterSprites.sprites).toHaveLength(CHARACTERS.length)
  for (const [x = -1, y = -1, w = 0, h = 0] of characterSprites.sprites) {
    expect(w).toBeGreaterThan(0)
    expect(h).toBeGreaterThan(0)
    expect(x).toBeGreaterThanOrEqual(0)
    expect(y).toBeGreaterThanOrEqual(0)
    expect(x + w).toBeLessThanOrEqual(characterSprites.width)
    expect(y + h).toBeLessThanOrEqual(characterSprites.height)
  }
})

it('keeps adjective pools and SHPD character names distinct with large uniqueness', () => {
  const traitSet = new Set(TRAITS)
  const toneSet = new Set(TONES)
  const charSet = new Set(CHARACTERS)
  expect(traitSet.size).toBe(TRAITS.length)
  expect(toneSet.size).toBe(TONES.length)
  expect(charSet.size).toBe(CHARACTERS.length)
  expect(TRAITS.length * TONES.length * CHARACTERS.length).toBeGreaterThan(
    500_000
  )

  const charWords = new Set(
    CHARACTERS.flatMap((c) => c.toLowerCase().split(/[^a-z]+/))
  )
  for (const word of TRAITS) {
    expect(toneSet.has(word)).toBe(false)
    expect(charWords.has(word.toLowerCase())).toBe(false)
  }
  for (const word of TONES) {
    expect(charWords.has(word.toLowerCase())).toBe(false)
  }

  const seen = new Set<string>()
  for (let i = 0; i < 1024; i++) {
    seen.add(alias(i.toString(16).padStart(16, '0')))
  }
  expect(seen.size).toBeGreaterThan(1000)
})

it('includes canonical SHPD heroes, NPCs, armor-ability allies, mobs, and bosses', () => {
  const roster = new Set<string>(CHARACTERS)
  for (const expected of [
    'Gnoll Exile',
    'Sewer Crab',
    'Goo',
    'Yog-Dzewa',
    'Tengu',
    'DM-300',
    'King of Dwarves',
    'Shadow Rogue',
    'Spirit Hawk',
    'Wooden Decoy',
    'Light Ally',
    'Earthen Guardian',
    'Shopkeeper',
    'Old Wandmaker',
    'Troll Blacksmith',
    'Sad Ghost',
    'Ambitious Imp',
    'Rat King',
    'Warrior',
    'Duelist',
    'Cleric',
  ]) {
    expect(roster.has(expected)).toBe(true)
  }
})
