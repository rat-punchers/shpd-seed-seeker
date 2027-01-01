import { expect, it } from 'bun:test'
import { nextRate, PoolRate } from '../../../src/features/search/rate'

it('keeps the rate level when 30s pool packets join a slow local scan', () => {
  const pool = new PoolRate(0)
  let state = {
    rate: 0,
    rateSamples: [] as { at: number; tested: number }[],
    poolTested: 0,
    poolRate: 0,
  }
  let local = 0
  const rates: number[] = []
  for (let now = 1_000; now <= 300_000; now += 1_000) {
    local += 1_000
    if (now % 30_000 === 0) {
      pool.add(210_000, now)
      state.poolTested += 210_000
      state.poolRate = pool.read(now)
    }
    state = { ...state, ...nextRate(state, local + state.poolTested, now) }
    if (now >= 30_000) rates.push(state.rate)
  }
  // 1K/s here and 7K/s from the pool, not 1K/s with 43K/s spikes.
  expect(Math.min(...rates)).toBeCloseTo(8_000, 5)
  expect(Math.max(...rates)).toBeCloseTo(8_000, 5)
  expect(pool.read(300_000 + 90_001)).toBe(0)
})
