import { expect, it } from 'bun:test'
import { formatRate } from '../../src/shared/format'

it('formats rates from single seeds up to billions', () => {
  const cases: [number, string][] = [
    [0.4, '0.4/s'],
    [812, '812/s'],
    [999.7, '1K/s'],
    [2_500, '2.5K/s'],
    [45_678, '45.7K/s'],
    [999_999, '1M/s'],
    [291_000_000, '291M/s'],
    [1_200_000_000, '1.2B/s'],
    [12_345_678_901, '12.3B/s'],
  ]
  for (const [rate, text] of cases) expect(formatRate(rate)).toBe(text)
})
