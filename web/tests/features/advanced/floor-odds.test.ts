import { beforeAll, expect, it } from 'bun:test'
import { builtInPresets } from '../../../src/app/store/presets'
import { analyzeQuery } from '../../../src/engine/wasm'
import {
  compareFloors,
  floorOdds,
} from '../../../src/features/advanced/settings/floor-odds'
import { endpoints } from '../../../src/features/advanced/settings/regions'
import {
  defaultQueryState,
  fromQueryJson,
  toQueryJson,
} from '../../../src/features/query/query'
import { validateQuery } from '../../../src/features/query/validation'
import { probabilityLabel } from '../../../src/shared/format'
import { loadEngine } from '../../engine/engine'

beforeAll(loadEngine)

it('compares presets and single items at the region limits without changing the query', async () => {
  const singleItems = [
    '{"max_depth":4,"requirements":[{"item":"ring_wealth","kind":"ring"}]}',
    '{"max_depth":9,"requirements":[{"item":"wand_frost","kind":"wand","upgrade":{"at_least":2}}]}',
    '{"max_depth":4,"requirements":[{"item":"ethereal_chains","kind":"artifact"}]}',
  ].map((json) => ({ ...fromQueryJson(json), autoApplyTrinket: true }))
  for (const query of [
    ...builtInPresets.map((preset) => preset.query),
    ...singleItems,
  ]) {
    expect(validateQuery(query).valid).toBe(true)
    const json = toQueryJson(query)
    const analysis = await analyzeQuery(json)
    expect(analysis).toMatchObject({ valid: true, impossible: false })
    const comparisons = await compareFloors(json)
    // Some presets end between shortcuts (DISINTEGRATE stops at 19).
    for (const [index, { depth }] of endpoints.entries()) {
      const expected =
        depth === query.maxDepth
          ? analysis
          : await analyzeQuery(toQueryJson({ ...query, maxDepth: depth }))
      expect(comparisons[index]).toEqual(floorOdds(expected))
    }
    expect(toQueryJson(query)).toBe(json)
  }
})

it('distinguishes a proven impossibility from a limit that excludes a required floor', async () => {
  const wand = fromQueryJson(
    '{"auto_apply_trinket":true,"requirements":[{"item":"wand_lightning","upgrade":{"at_least":3}}]}'
  )
  const odds = await compareFloors(toQueryJson(wand))
  expect(odds[0]?.label).toBe('Impossible')
  expect(odds[0]?.reason).toContain('floor 7')
  expect(odds[1]?.reason).toBeUndefined()
  const filtered = toQueryJson({
    ...defaultQueryState(),
    floorRequirements: [{ depth: 17, feeling: 'dark', any_rooms: ['garden'] }],
  })
  const limits = await compareFloors(filtered)
  expect(limits.map((value) => !!value.reason)).toEqual([
    true,
    true,
    true,
    false,
    false,
  ])
  expect(limits[0]?.label).toBe('Unavailable')
  expect(limits[4]).toEqual(floorOdds(await analyzeQuery(filtered)))
})

it('shows unknown, rare and common probabilities without promising a match', () => {
  function label(probability: number | null) {
    return floorOdds({ valid: true, impossible: false, notes: [], probability })
      .label
  }
  expect(label(null)).toBe('Unknown')
  expect(label(0)).toBe('≈ 0')
  expect(label(0.002)).toBe('1 in 500')
  expect(label(0.8)).toBe('80%')
  expect(label(0.999)).toBe('>99%')
  expect(probabilityLabel(0.8)).toBe('Match probability ≈ 80%')
})
