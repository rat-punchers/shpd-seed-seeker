import { afterEach, beforeEach, describe, expect, it } from 'bun:test'
import type { SeedReport } from '../../../src/engine/types'
import {
  resultMatches,
  resultPosition,
  stepActiveResult,
  stepResult,
  swipeDelta,
  typingOrModal,
} from '../../../src/features/analyze/navigation'
import { scoutLinkSeed } from '../../../src/features/analyze/seed-link'
import {
  $activeSeedId,
  $sessions,
  openSeed,
  resetSessions,
  setReportClient,
} from '../../../src/features/analyze/sessions'
import {
  initialCoordinatorState,
  RESULT_CAP,
} from '../../../src/features/search/coordinator-state'
import { searchStore } from '../../../src/features/search/store'

const SEEDS = ['AAA-AAA-AAB', 'AAA-AAA-AAC', 'AAA-AAA-AAD']

describe('result shortcuts', () => {
  function blocked(target: HTMLElement) {
    let skipped = false
    target.addEventListener(
      'keydown',
      (event) => {
        skipped = typingOrModal(event)
      },
      { once: true }
    )
    target.dispatchEvent(new KeyboardEvent('keydown', { key: 'j' }))
    return skipped
  }

  it('leaves text entry and menu type-ahead alone', () => {
    expect(blocked(document.createElement('input'))).toBe(true)
    for (const role of ['menu', 'combobox', 'listbox']) {
      const menu = document.createElement('div')
      menu.setAttribute('role', role)
      const child = document.createElement('span')
      menu.append(child)
      expect(blocked(child)).toBe(true)
    }
    expect(blocked(document.createElement('button'))).toBe(false)
  })

  it('ignores a key that another control consumed', () => {
    const event = new KeyboardEvent('keydown', { key: 'j', cancelable: true })
    event.preventDefault()
    expect(typingOrModal(event)).toBe(true)
  })
})

describe('result position and steps', () => {
  it('locates a result and ignores other seeds', () => {
    expect(resultPosition(SEEDS, 'AAA-AAA-AAC')).toEqual({ index: 1, total: 3 })
    expect(resultPosition(SEEDS, 'ZZZ-ZZZ-ZZZ')).toBeUndefined()
    expect(resultPosition(SEEDS, undefined)).toBeUndefined()
  })

  it('steps within the list and stops at its ends', () => {
    expect(stepResult(SEEDS, 'AAA-AAA-AAB', 1)).toBe('AAA-AAA-AAC')
    expect(stepResult(SEEDS, 'AAA-AAA-AAC', -1)).toBe('AAA-AAA-AAB')
    expect(stepResult(SEEDS, 'AAA-AAA-AAD', 1)).toBeUndefined()
    expect(stepResult(SEEDS, 'AAA-AAA-AAB', -1)).toBeUndefined()
    expect(stepResult(SEEDS, 'ZZZ-ZZZ-ZZZ', 1)).toBeUndefined()
  })

  it('reads a long horizontal swipe as a step and anything else as a scroll', () => {
    const start = { x: 200, y: 300 }
    expect(swipeDelta(start, { x: 100, y: 310 })).toBe(1)
    expect(swipeDelta(start, { x: 300, y: 290 })).toBe(-1)
    expect(swipeDelta(start, { x: 170, y: 300 })).toBe(0)
    expect(swipeDelta(start, { x: 100, y: 400 })).toBe(0)
  })
})

describe('stepping the active tab through Find results', () => {
  const requests: unknown[] = []
  beforeEach(() => {
    requests.length = 0
    setReportClient((request) => {
      requests.push(request)
      return {
        promise: Promise.resolve({
          seed: { code: request.seed, value: 0, daily: false },
          trinkets: { offers: [], selected: null, transmutationOrder: [] },
        } as unknown as SeedReport),
        cancel: () => {},
      }
    })
    searchStore.setState(() => ({
      ...initialCoordinatorState(),
      state: 'completed',
      query: { requirements: [{ kind: 'ring' }] },
      matches: SEEDS.map((code, value) => ({
        code,
        value,
        selectedTrinket: value === 1 ? null : 'mimic_tooth',
      })),
    }))
  })
  afterEach(() => {
    resetSessions()
    searchStore.setState(() => initialCoordinatorState())
  })

  it('replaces the active result with its neighbour and the search context', async () => {
    await openSeed({ seed: 'AAA-AAA-AAB', results: 1 })
    expect(stepActiveResult(-1)).toBe(false)
    expect(stepActiveResult(1)).toBe(true)
    expect(
      $sessions.get().map((session) => [session.id, session.seed])
    ).toEqual([['results-1', 'AAA-AAA-AAC']])
    expect($activeSeedId.get()).toBe('results-1')
    expect(requests.at(-1)).toEqual({
      seed: 'AAA-AAA-AAC',
      query: { requirements: [{ kind: 'ring' }] },
      trinket: 'none',
    })
  })

  it('stops at the last visible match even when the worker saved more', async () => {
    const matches = Array(RESULT_CAP - 1).fill({
      code: 'AAA-AAA-AAB',
      value: 1,
    })
    matches.push(
      { code: 'AAA-AAA-AAC', value: 2 },
      { code: 'AAA-AAA-AAD', value: 3 }
    )
    searchStore.setState((state) => ({ ...state, matches }))
    await openSeed({ seed: 'AAA-AAA-AAC', results: 1 })
    expect(resultMatches(1)).toHaveLength(RESULT_CAP)
    expect(stepActiveResult(1)).toBe(false)
    expect(searchStore.state.matches.at(-1)?.code).toBe('AAA-AAA-AAD')
  })

  it('opens another seed of the same results in the same tab', async () => {
    await openSeed({ seed: 'AAA-AAA-AAB', results: 1 })
    await openSeed({ seed: 'AAA-AAA-AAD', results: 1 })
    await openSeed({ seed: 'AAA-AAA-AAB' })
    expect(
      $sessions.get().map((session) => [session.id, session.seed])
    ).toEqual([
      ['results-1', 'AAA-AAA-AAD'],
      ['AAA-AAA-AAB', 'AAA-AAA-AAB'],
    ])
  })

  it('does nothing for a seed that is not a result or not from Find', async () => {
    await openSeed({ seed: 'ZZZ-ZZZ-ZZZ', results: 1 })
    expect(stepActiveResult(1)).toBe(false)
    await openSeed({ seed: 'AAA-AAA-AAB' })
    expect(stepActiveResult(1)).toBe(false)
  })
})

describe('?scout= links', () => {
  it('reads the seed from the query string', () => {
    expect(scoutLinkSeed('?scout=abc-def-ghi')).toBe('abc-def-ghi')
    expect(scoutLinkSeed('?scout=')).toBeUndefined()
    expect(scoutLinkSeed('')).toBeUndefined()
  })
})
