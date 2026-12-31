import type { Page } from '@playwright/test'
import { STORAGE_PREFIX } from './app'

const now = Date.UTC(2026, 11, 30, 14, 35)
function listing(
  index: number,
  title: string,
  item: string,
  target: string,
  depth: number,
  helpers: number,
  rate: number,
  tested: number,
  codes: string[] = []
) {
  return {
    title,
    helpers,
    searching: rate > 0,
    room: String(index).repeat(24),
    joinToken: String(index).repeat(32),
    updatedAt: now,
    summary: {
      run: String(index).repeat(36),
      item,
      target,
      depth,
      rate,
      tested,
      phase: rate ? 'searching' : 'completed',
      challenges: index === 2 ? ['into_darkness'] : [],
      matches: codes.length,
      seeds: codes.map((code) => ({ code })),
    },
  }
}

export function communityFixture() {
  const searches = [
    listing(
      1,
      'A fortune in the sewers',
      'ring_wealth',
      'Ring of Wealth +3',
      4,
      0,
      18200,
      1230410
    ),
    listing(
      2,
      'Garden of wonders',
      'wand_regrowth',
      'Wand of Regrowth +2 · Sandals of Nature',
      9,
      2,
      145200,
      8660200,
      ['ABC-DEF-GHI', 'GEM-RED-SUN']
    ),
    listing(
      3,
      'The perfect duelist',
      'greatsword',
      'Greatsword +3 · Plate Armor +2',
      14,
      3,
      246000,
      19590200
    ),
    listing(
      4,
      'Blood and chains',
      'chalice_of_blood',
      'Chalice of Blood · Ethereal Chains',
      6,
      5,
      131500,
      14515679,
      ['RED-RAT-IMP']
    ),
    listing(
      5,
      'Speedrun starter',
      'ring_haste',
      'Ring of Haste +2',
      2,
      0,
      0,
      3674612,
      ['GOO-INK-POT']
    ),
  ]
  const finds = searches
    .filter((s) => s.summary.matches > 0)
    .map(({ title, summary }, index) => ({
      title,
      summary,
      foundAt: now - (index * 16 + 3) * 60_000,
    }))
  const leaders = [
    '2c0b00000000a016',
    '910500000000b54c',
    '12070000000009de',
    '5a09000000001ab2',
    '7832000000002fd5',
  ].map((id, i) => ({
    id,
    tested: [14382480, 9567738, 7351330, 3410120, 1897523][i],
  }))
  const history = Array.from({ length: 60 }, (_, i) => ({
    at: now - (59 - i) * 60_000,
    rate:
      i === 59
        ? 540900
        : Math.round(
            85000 +
              Math.sin(i / 2) * 35500 +
              Math.cos(i * 2) * 20400 +
              (i > 11 ? 135000 : 0) +
              (i > 31 ? 186000 : 0) +
              (i > 49 ? 114000 : 0)
          ),
  }))
  return { searches, finds, leaders, history, now }
}

export async function serveCommunity(
  page: Page,
  snapshot = communityFixture()
) {
  await page.route('**/cluster/lobby?view=community', (route) =>
    route.fulfill({ json: snapshot })
  )
}

export async function prepareRoomSearch(page: Page) {
  await page.addInitScript((prefix) => {
    localStorage.setItem(`${prefix}gpu`, 'off')
    localStorage.setItem(`${prefix}workers`, '1')
    const query = { max_depth: 1, requirements: [{ kind: 'ring' }] }
    const search = {
      state: 'cancelled',
      query,
      queryJson: JSON.stringify(query),
      total: 32,
      segments: [[{ startSeed: 0, endSeedExclusive: 32 }]],
    }
    localStorage.setItem(
      `${prefix}results-tabs`,
      JSON.stringify({
        version: 1,
        activeId: 1,
        nextId: 2,
        tabs: [{ id: 1, search }],
      })
    )
  }, STORAGE_PREFIX)
}
