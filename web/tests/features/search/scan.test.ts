import { afterEach, beforeAll, expect, it } from 'bun:test'
import type {
  ScreenRequest,
  ScreenResponse,
} from '../../../src/engine/gpu-protocol'
import { SearchSession } from '../../../src/engine/pkg/seedfinder.js'
import type { SearchWorkerResponse } from '../../../src/features/search/protocol'
import { remainingSegments } from '../../../src/features/search/refine'
import { runScan, type ScanSession } from '../../../src/features/search/scan'
import { ScreenedWindows } from '../../../src/features/search/screened-windows'
import type { SeedRange } from '../../../src/features/search/traversal'
import { loadEngine } from '../../engine/engine'

beforeAll(loadEngine)

const ports: MessagePort[] = []
afterEach(() => {
  for (const port of ports.splice(0)) port.close()
})

const ranges = (...pairs: [number, number][]): SeedRange[] =>
  pairs.map(([startSeed, endSeedExclusive]) => ({
    startSeed,
    endSeedExclusive,
  }))

/** The engine's session over seeds that `matches`, `cap` results at most. */
const fakeSession =
  (matches: (seed: number) => boolean, cap: number) =>
  (_query: string, start: number, end: number): ScanSession => {
    let cursor = start
    let accepted = 0
    const run = (seeds: Iterable<number>, count: number) => {
      const found: number[] = []
      const base = cursor
      cursor = Math.min(end, base + count)
      for (const seed of seeds) {
        if (seed >= end || !matches(seed)) continue
        found.push(seed)
        accepted += 1
        if (accepted === cap) {
          cursor = seed + 1
          break
        }
      }
      return JSON.stringify({
        state: accepted === cap || cursor === end ? 'completed' : 'running',
        tested: cursor - start,
        matches: found.map((value) => ({ value, code: String(value) })),
      })
    }
    return {
      free: () => {},
      advance: (count) =>
        run(
          Array.from({ length: count }, (_, at) => cursor + at),
          count
        ),
      advance_screened: (offsets, count) =>
        run(
          [...offsets].map((at) => cursor + at),
          count
        ),
    }
  }

/** Windows answered by a GPU that keeps every seed that `keeps`. */
function screenedBy(keeps: (seed: number) => boolean) {
  const windows = new ScreenedWindows(() => {})
  const asked: ScreenRequest[] = []
  const { port1, port2 } = new MessageChannel()
  ports.push(port1, port2)
  port2.onmessage = ({ data }: MessageEvent<ScreenRequest>) => {
    asked.push(data)
    port2.postMessage({
      type: 'screened',
      id: data.id,
      offsets: Uint32Array.from({ length: data.count }, (_, at) => at).filter(
        (at) => keeps(data.startSeed + at)
      ),
    } satisfies ScreenResponse)
  }
  windows.receive({ type: 'gpu:port', port: port1 })
  windows.receive({ type: 'gpu:mode', on: true, sessionId: 1 })
  return { windows, asked }
}

async function scan(
  segments: SeedRange[],
  openSession: (query: string, start: number, end: number) => ScanSession,
  windows = new ScreenedWindows(() => {}),
  queryJson = '{}',
  stopAfter = Number.POSITIVE_INFINITY
) {
  const posted: SearchWorkerResponse[] = []
  const found: number[] = []
  let yields = 0
  await runScan(
    { type: 'search:start', queryJson, segments, sessionId: 1 },
    {
      openSession,
      windows,
      post: (message) => {
        posted.push(message)
        if (message.type === 'search:progress')
          found.push(...message.matches.map((match) => match.value))
      },
      yieldToMessages: () => {
        yields += 1
        return new Promise((resolve) => setImmediate(resolve))
      },
      current: () => true,
      stopped: () => yields >= stopAfter,
    }
  )
  const end = posted.at(-1)
  return {
    end: end?.type,
    scanned: end && 'scanned' in end ? end.scanned : [],
    found: found.sort((a, b) => a - b),
    duplicates: found.length - new Set(found).size,
  }
}

const SEGMENTS = ranges([1_000, 401_003], [2_000_000, 2_250_000])
const wanted = (seed: number) => seed % 97 === 0
const kept = (seed: number) => seed % 97 === 0 || seed % 101 === 0

it('finds the same seeds with the GPU, across result caps', async () => {
  // The cap ends a session inside a chunk; the rest of the chunk must not
  // count as tested.
  const plain = await scan(SEGMENTS, fakeSession(wanted, 5))
  const { windows, asked } = screenedBy(kept)
  const screened = await scan(SEGMENTS, fakeSession(wanted, 5), windows)
  expect(asked.length).toBeGreaterThan(0)
  expect(screened).toEqual(plain)
  expect(plain.end).toBe('search:done')
  expect(plain.scanned).toEqual([400_003, 250_000])
  expect(plain.duplicates).toBe(0)
})

it('only asks about seeds inside its segments', async () => {
  const { windows, asked } = screenedBy(kept)
  await scan(SEGMENTS, fakeSession(wanted, 1_024), windows)
  for (const { startSeed, count } of asked)
    expect(
      SEGMENTS.some(
        (segment) =>
          startSeed >= segment.startSeed &&
          startSeed + count <= segment.endSeedExclusive
      )
    ).toBe(true)
})

it('loses no seed when it stops inside a window and resumes', async () => {
  const plain = await scan(SEGMENTS, fakeSession(wanted, 1_024))
  const found: number[] = []
  let left = SEGMENTS
  let runs = 0
  while (left.length > 0) {
    const part = await scan(
      left,
      fakeSession(wanted, 1_024),
      screenedBy(kept).windows,
      '{}',
      6 + runs * 5
    )
    found.push(...part.found)
    left = remainingSegments([left], { 0: part.scanned })
    runs += 1
  }
  expect(runs).toBeGreaterThan(2)
  expect(found.sort((a, b) => a - b)).toEqual(plain.found)
})

it("tests only the kept seeds with the engine's own session", async () => {
  const queryJson = JSON.stringify({
    max_depth: 3,
    requirements: [{ kind: 'ring' }],
  })
  const open = (...range: [string, number, number]) =>
    new SearchSession(...range)
  const segments = ranges([5_000_000, 5_000_200])
  const plain = await scan(segments, open, undefined, queryJson)
  expect(plain.found.length).toBeGreaterThan(0)
  const matches = new Set(plain.found)
  const { windows, asked } = screenedBy(
    (seed) => matches.has(seed) || seed % 50 === 0
  )
  expect(await scan(segments, open, windows, queryJson)).toEqual(plain)
  expect(asked.length).toBeGreaterThan(0)
})
