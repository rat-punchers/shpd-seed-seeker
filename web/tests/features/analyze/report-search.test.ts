import { describe, expect, it } from 'bun:test'
import { isListed } from '../../../src/features/analyze/report/floor-items'
import {
  reportHits,
  reportIndex,
} from '../../../src/features/analyze/report/report-search'
import { realReport } from './fixtures'

describe('search within a seed report', () => {
  it('indexes exactly the visible items, including quest rewards and repeated drops', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    const index = reportIndex(report)
    const expected = report.floors.flatMap((floor) =>
      floor.items.filter(isListed)
    )
    const actual = index.flatMap(({ destination }) =>
      destination.kind === 'item' ? [destination.item] : []
    )
    expect(actual).toEqual(expected)
    expect(reportHits(index, 'ceremonial candle')).toHaveLength(0)
    expect(reportHits(index, 'vault treasure')).toHaveLength(15)
    const duplicates = reportHits(index, 'healing potion shop prison')
    expect(duplicates.map((hit) => hit.depth)).toEqual([6, 6, 6])
    const slots = duplicates.flatMap(({ destination }) =>
      destination.kind === 'item' ? [destination.item] : []
    )
    expect(slots[0]).not.toBe(slots[1])
  })

  it('looks up appearances, effects and sources in any word order', async () => {
    const index = reportIndex(await realReport('aaa-aaa-aaa.json'))
    const depths = (query: string) =>
      reportHits(index, query).map((hit) => hit.depth)
    expect(depths('KaUnAn')).toEqual(depths('Scroll of upgrade'))
    expect(depths('KaUnAn')).toHaveLength(15)
    expect(depths('crimson')).toEqual(depths('potion of strength'))
    expect(depths('quartz +2')).toEqual([19])
    expect(depths('  Frost   crystal wand ')).toEqual([6])
    expect(depths('katana blazing')).toEqual([7])
    expect(depths('assassins blade')).toEqual([16])
    expect(depths('wand that does not exist')).toEqual([])
    expect(depths('secret laboratory')).toEqual([17])
    expect(depths('chasm floor')).toEqual([2, 22])
    expect(depths('floor 7')).toEqual([7])
    expect(depths('24')).toEqual([24])
    expect(depths('25')).toEqual([])
    expect(depths('DM300')).toEqual([15])
    expect(depths('crystal mine')).toEqual([13])
  })

  it('names the matching offer on the Catalyst instead of calling it a match', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    const [offer] = report.trinkets.offers
    const catalyst = report.floors
      .flatMap((floor) => floor.items)
      .find((item) => item.id === 'trinket_catalyst')
    if (!offer || !catalyst) throw new Error('Missing Catalyst')
    offer.matched = true
    catalyst.matched = true
    const [hit] = reportHits(reportIndex(report), offer.name)
    expect(hit?.title).toBe('Magical catalyst')
    expect(hit?.detail).toContain(`Offers ${offer.name}`)
    expect(hit?.detail).not.toContain('Query match')
  })

  it('offers query matches and landmarks before typing', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    const slot = report.floors[0]?.items.find(isListed)
    if (!slot) throw new Error('Missing first-floor item')
    slot.matched = true
    const index = reportIndex(report)
    const highlights = reportHits(index, '  ')
    const at = (kind: string) =>
      highlights
        .filter(({ destination }) => destination.kind === kind)
        .map((hit) => hit.depth)
    expect(at('item')).toEqual([1])
    expect(at('quest')).toEqual([3, 9, 13, 19])
    expect(at('boss')).toEqual([5, 10, 15, 20])
    expect(at('pot')).toEqual([4, 9, 13, 17, 19, 23])
  })

  it('only indexes the sections reported by the engine', async () => {
    const report = await realReport('aaa-aaa-aaa.json')
    const index = reportIndex({ ...report, sections: ['allItems'] })
    expect(reportHits(index, 'KAUNAN')).toHaveLength(0)
    expect(reportHits(index, 'Scroll of upgrade')).toHaveLength(15)
    expect(reportHits(index, 'Crystal Mine')).toHaveLength(0)
    expect(reportHits(index, 'Chasm floor')).toHaveLength(0)
    expect(reportHits(index, 'Secret laboratory')).toHaveLength(0)
    expect(index.some((hit) => hit.destination.kind === 'quest')).toBe(false)
  })
})
