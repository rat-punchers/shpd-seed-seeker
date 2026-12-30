import { beforeAll, expect, it } from 'bun:test'
import type { Report } from '../../../src/features/environments/protocol'
import {
  implausibleRemoteSpeed,
  MAX_LEASE_DURATION_MS,
  MAX_REMOTE_CHUNK,
  nextSize,
  Ranges,
} from '../../../src/features/environments/ranges'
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

it('guards nextSize growth against instantaneous replies and caps remote chunks', () => {
  const lease = {
    id: 'helper',
    slot: 0,
    job: -1,
    range: range(0, 256),
    cursor: 256,
    issuedAt: 1_000,
    startedAt: 1_000,
    lastProgress: 1_001,
  }
  // Instantaneous 1ms reply must not jump to 512,000 or 16,777,216.
  expect(nextSize(lease, 1_001)).toBe(1_024)
  expect(
    nextSize(
      { ...lease, range: range(0, 500_000), cursor: 500_000 },
      1_001,
      MAX_REMOTE_CHUNK
    )
  ).toBe(MAX_REMOTE_CHUNK)
})

it('expires slow-drip leases once MAX_LEASE_DURATION_MS elapses despite fresh progress', () => {
  const ranges = new Ranges([range(0, 10_000)])
  const lease = take(ranges, 'drip', 0, 10_000, 1_000)
  // Drip 1 seed every 19s so idle timeout (20s) never triggers.
  for (let i = 1; i <= 6; i++) {
    const t = 1_000 + i * 19_000
    expect(
      ranges.commit(
        'drip',
        { type: 'progress', job: lease.job, from: i - 1, to: i, matches: [] },
        t
      )
    ).toBe(lease)
    expect(ranges.expired(t)).toEqual([])
  }
  // At 120s + 1ms since issuedAt, the lease must expire even with recent lastProgress.
  const expiredAt = 1_000 + MAX_LEASE_DURATION_MS + 1
  expect(ranges.expired(expiredAt)).toEqual([lease])
})

it('flags empty large remote progress claims exceeding 5M seeds/sec', () => {
  const lease = {
    id: 'peer',
    slot: 0,
    job: -1,
    range: range(0, 8_192),
    cursor: 0,
    issuedAt: 1_000,
    startedAt: 1_000,
    lastProgress: 1_000,
  }
  expect(
    implausibleRemoteSpeed(
      lease,
      { type: 'progress', job: -1, from: 0, to: 4_096, matches: [] },
      false,
      1_000.5
    )
  ).toBe(true)
  expect(
    implausibleRemoteSpeed(
      lease,
      { type: 'progress', job: -1, from: 0, to: 4_096, matches: [] },
      false,
      1_002
    )
  ).toBe(false)
  expect(
    implausibleRemoteSpeed(
      lease,
      { type: 'progress', job: -1, from: 0, to: 256, matches: [] },
      false,
      1_000
    )
  ).toBe(false)
  expect(
    implausibleRemoteSpeed(
      lease,
      {
        type: 'progress',
        job: -1,
        from: 0,
        to: 4_096,
        matches: [{ value: 7, code: 'AAA-AAA-AAH', selectedTrinket: null }],
      },
      false,
      1_000
    )
  ).toBe(false)
})
