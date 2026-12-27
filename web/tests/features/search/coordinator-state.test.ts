import { describe, expect, it } from 'bun:test'
import {
  applyProgress,
  type CoordinatorState,
  calculateRate,
  importedResultsState,
  initialCoordinatorState,
  markWorkerDone,
  mergeMatches,
} from '../../../src/features/search/coordinator-state'

const match = (value: number) => ({
  value,
  code: value.toString().padStart(9, 'A'),
})

describe('coordinator aggregation', () => {
  it('merges and sorts batches while dropping duplicate seeds', () => {
    expect(
      mergeMatches([match(4), match(2)], [match(3), match(2)]).matches.map(
        (item) => item.value
      )
    ).toEqual([2, 3, 4])
  })
  it('reports the cap without evicting any delivered match', () => {
    // Every delivered match belongs to a region recorded as scanned; evicting
    // one at the cap would silently lose it for a later refine.
    const merged = mergeMatches(
      [],
      Array.from({ length: 1_030 }, (_, value) => match(value))
    )
    expect(merged.matches).toHaveLength(1_030)
    expect(merged.capped).toBe(true)
  })
  it('does not report the cap when duplicates collapse below it', () => {
    const seeds = Array.from({ length: 1_000 }, (_, value) => match(value))
    const merged = mergeMatches(seeds, seeds)
    expect(merged.matches).toHaveLength(1_000)
    expect(merged.capped).toBe(false)
  })
  it('calculates rate over synthetic progress samples', () => {
    expect(
      calculateRate([
        { at: 1_000, tested: 2_000 },
        { at: 3_000, tested: 8_000 },
      ])
    ).toBe(3_000)
  })
  it('measures the rate between changes of tested, and keeps it in between', () => {
    let state = {
      ...initialCoordinatorState(1_000_000),
      state: 'running' as const,
      sessionId: 3,
      workerCount: 1,
    } as CoordinatorState
    const progress = (now: number, scanned: number) => {
      state = applyProgress(state, {
        sessionId: 3,
        workerId: 0,
        scanned: [scanned],
        matches: [],
        now,
      })
      return state.rate
    }
    expect(progress(1_000, 100)).toBe(0)
    expect(progress(2_000, 1_100)).toBe(1_000)
    // Reports without progress do not dilute it.
    expect(progress(3_000, 1_100)).toBe(1_000)
    expect(progress(4_000, 1_100)).toBe(1_000)
    expect(state.rateSamples).toHaveLength(2)
    expect(progress(5_000, 4_100)).toBe(1_000)
    // One change in a long while still has the change before it.
    expect(progress(25_000, 104_100)).toBe(5_000)
  })
  it('tracks per-segment scan positions and sums them into tested', () => {
    const state = {
      ...initialCoordinatorState(100),
      state: 'running' as const,
      sessionId: 3,
      workerCount: 2,
      startedAt: 1_000,
    }
    const updated = applyProgress(state, {
      sessionId: 3,
      workerId: 0,
      scanned: [40, 5],
      matches: [match(1)],
      now: 2_000,
    })
    expect(updated.workerScanned[0]).toEqual([40, 5])
    expect(updated.tested).toBe(45)
  })
  it('ignores stale session progress', () => {
    const state = {
      ...initialCoordinatorState(100),
      state: 'running' as const,
      sessionId: 3,
      workerCount: 1,
      startedAt: 1_000,
    }
    const updated = applyProgress(state, {
      sessionId: 2,
      workerId: 0,
      scanned: [10],
      matches: [match(1)],
      now: 2_000,
    })
    expect(updated).toBe(state)
  })
  it('replaces state with imported results in file order and keeps the query snapshot', () => {
    const previous = {
      ...initialCoordinatorState(100),
      state: 'completed' as const,
      sessionId: 5,
      tested: 42,
      matches: [match(9)],
    }
    const imported = importedResultsState(previous, [match(3), match(1)], {
      requirements: [{ kind: 'wand' }],
    })
    expect(imported.state).toBe('imported')
    expect(imported.sessionId).toBe(5)
    expect(imported.tested).toBe(0)
    expect(imported.matches.map((item) => item.value)).toEqual([3, 1])
    expect(imported.capped).toBe(false)
    expect(imported.importedDropped).toBe(0)
    expect(imported.query).toEqual({ requirements: [{ kind: 'wand' }] })
  })
  it("reports the engine's dropped count and the cap without re-deriving either", () => {
    // The decoder already deduplicated and capped; this only reports what it
    // removed, so the drop count is never recomputed from the kept list.
    const deduped = importedResultsState(
      initialCoordinatorState(100),
      [match(3), match(1)],
      { requirements: [] },
      1
    )
    expect(deduped.matches.map((item) => item.value)).toEqual([3, 1])
    expect(deduped.importedDropped).toBe(1)
    expect(deduped.capped).toBe(false)

    const imported = importedResultsState(
      initialCoordinatorState(100),
      Array.from({ length: 1_024 }, (_, value) => match(value)),
      { requirements: [] },
      6
    )
    expect(imported.matches).toHaveLength(1_024)
    expect(imported.capped).toBe(true)
    expect(imported.importedDropped).toBe(6)
  })
})

describe('stop bookkeeping', () => {
  const running = () => ({
    ...initialCoordinatorState(100),
    state: 'running' as const,
    sessionId: 3,
    workerCount: 2,
    startedAt: 1_000,
  })

  it('accepts the final progress flush while stopping', () => {
    const stopping = { ...running(), state: 'stopping' as const }
    const updated = applyProgress(stopping, {
      sessionId: 3,
      workerId: 0,
      scanned: [40],
      matches: [match(7)],
      now: 2_000,
    })
    expect(updated.workerScanned[0]).toEqual([40])
    expect(updated.matches.map((item) => item.value)).toEqual([7])
    expect(updated.state).toBe('stopping')
  })

  it('records exact final worker positions and cancels once all workers stop', () => {
    let state: CoordinatorState = { ...running(), state: 'stopping' }
    state = markWorkerDone(state, {
      sessionId: 3,
      workerId: 0,
      scanned: [55],
      kind: 'stopped',
      now: 2_000,
    })
    expect(state.state).toBe('stopping')
    state = markWorkerDone(state, {
      sessionId: 3,
      workerId: 1,
      scanned: [30, 15],
      kind: 'done',
      now: 2_100,
    })
    expect(state.state).toBe('cancelled')
    expect(state.workerScanned).toEqual({ 0: [55], 1: [30, 15] })
    expect(state.tested).toBe(100)
  })

  it('completes a running search when every worker reports done', () => {
    let state: CoordinatorState = running()
    state = markWorkerDone(state, {
      sessionId: 3,
      workerId: 0,
      scanned: [50],
      kind: 'done',
      now: 2_000,
    })
    state = markWorkerDone(state, {
      sessionId: 3,
      workerId: 1,
      scanned: [50],
      kind: 'done',
      now: 2_100,
    })
    expect(state.state).toBe('completed')
  })

  it('ignores terminal reports from stale sessions', () => {
    const state = running()
    expect(
      markWorkerDone(state, {
        sessionId: 2,
        workerId: 0,
        scanned: [10],
        kind: 'done',
        now: 2_000,
      })
    ).toBe(state)
  })
})
