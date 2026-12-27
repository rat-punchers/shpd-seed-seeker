import { beforeAll, expect, it } from 'bun:test'
import {
  filter_seeds,
  SearchSession,
} from '../../../src/engine/pkg/seedfinder.js'
import type { SearchAdvance } from '../../../src/engine/types'
import { fromQueryJson, toQueryJson } from '../../../src/features/query/query'
import { loadEngine, reportItems, reportOf } from '../../engine/engine'

beforeAll(loadEngine)

it('search, refinement and Analyze agree on sharing a Frost copy', () => {
  // The compatible rewards include a +2 Frost and a +0 Frost but no
  // separate upgraded wand. The other upgraded offers conflict with them.
  const seed = 'AAA-AAA-AAE'
  for (const allowExtraCopies of [false, true]) {
    const state = fromQueryJson(
      JSON.stringify({
        requirements: [
          { item: 'wand_frost' },
          { item: 'wand_frost' },
          {
            kind: 'wand',
            upgrade: { at_least: 1 },
            allow_extra_copies: allowExtraCopies,
          },
        ],
      })
    )
    const json = toQueryJson(state)
    const session = new SearchSession(json, 4, 5)
    try {
      const { matches } = JSON.parse(session.advance(1)) as SearchAdvance
      expect(matches.map((match) => match.code)).toEqual(
        allowExtraCopies ? [seed] : []
      )
      expect(JSON.parse(filter_seeds(json, new Float64Array([4])))).toEqual(
        matches
      )
    } finally {
      session.free()
    }
    const report = reportOf({ seed, query: JSON.parse(json) })
    expect(report.query).toEqual({
      matchedRequirements: allowExtraCopies ? 3 : 2,
      totalRequirements: 3,
    })
    if (allowExtraCopies) {
      expect(
        reportItems(report)
          .filter((item) => item.matched)
          .map((item) => [item.id, item.upgrade])
      ).toEqual([
        ['wand_frost', 2],
        ['wand_frost', 0],
      ])
    }
  }
})
