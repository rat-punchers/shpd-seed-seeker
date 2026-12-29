import { beforeAll, expect, it } from 'bun:test'
import type { Report } from '../../../src/features/environments/protocol'
import { Ranges } from '../../../src/features/environments/ranges'
import { partitionRotated } from '../../../src/features/search/traversal'
import { loadEngine } from '../../engine/engine'

beforeAll(loadEngine)

function take(ranges: Ranges, ...args: Parameters<Ranges['take']>) {
  const lease = ranges.take(...args)
  if (!lease) throw new Error('Expected a lease')
  return lease
}

const range = (startSeed: number, endSeedExclusive: number) => ({
  startSeed,
  endSeedExclusive,
})

it('reissues only uncommitted tails across a rotation and ignores stale reports', () => {
  const ranges = new Ranges(partitionRotated(100, 1, 70).flat())
  const a = take(ranges, 'a', 0, 50, 0)
  const b = take(ranges, 'b', 0, 50, 0)
  expect(a.range).toEqual(range(70, 100))
  expect(b.range).toEqual(range(0, 50))
  const report: Report = {
    type: 'progress',
    job: b.job,
    from: 0,
    to: 11,
    matches: [{ value: 7, code: 'AAA-AAA-AAH', selectedTrinket: null }],
  }
  expect(ranges.commit('a', report, 1)).toBe('stale')
  expect(ranges.commit('b', report, 1)).toBe(b)
  expect(ranges.commit('b', report, 2)).toBe('invalid')
  ranges.release(b)
  ranges.release(b)
  expect(ranges.remaining()).toEqual([
    range(70, 100),
    range(11, 50),
    range(50, 70),
  ])
  const retry = take(ranges, 'b', 1, 256, 5)
  expect(retry.job).not.toBe(b.job)
  expect(retry.range).toEqual(range(11, 50))
  const tail = { ...report, from: 11, to: 50, matches: [] }
  expect(ranges.commit('b', tail, 6)).toBe('stale')
  expect(ranges.commit('b', { ...tail, job: retry.job }, 7)).toBe(retry)
  expect(ranges.remaining()).toEqual([range(70, 100), range(50, 70)])
})

it('never commits a gap, malformed recipe or unowned seed', () => {
  const ranges = new Ranges([range(5, 20)])
  const { job } = take(ranges, 'a', 1, 20, 0)
  const match = { value: 7, code: 'AAA-AAA-AAH', selectedTrinket: null }
  const report: Report = {
    type: 'progress',
    job,
    from: 5,
    to: 10,
    matches: [match],
  }
  for (const change of [
    { from: 6 },
    { to: 5 },
    { to: 5.5 },
    { to: 21 },
    { matches: [match, match] },
    { matches: [{ ...match, value: 4 }] },
    { matches: [{ ...match, value: 8 }] },
    { matches: [{ ...match, selectedTrinket: 'bogus' }] },
    { matches: [{ ...match, selectedTrinket: undefined }] },
    { matches: [{ ...match, selectedTrinket: 'mimic_tooth' }] },
    { matches: [{ code: 'AAA-AAA-AAK', value: 10 }] },
    { matches: [null] },
    { matches: {} },
  ]) {
    expect(ranges.commit('a', { ...report, ...change } as Report, 1)).toBe(
      'invalid'
    )
    expect(ranges.remaining()).toEqual([range(5, 20)])
  }
  expect(ranges.commit('a', { type: 'failed', job }, 2)).toBe('failed')
  expect(ranges.remaining()).toEqual([range(5, 20)])
})
