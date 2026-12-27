import { afterEach, beforeAll, describe, expect, it } from 'bun:test'
import { formatSeedCode } from '../../../src/engine/wasm'
import {
  $seedFormatterReady,
  caretAfterSignificant,
  invalidDailyDate,
  isCompleteSeedInput,
  loadSeedFormatter,
  mayCompleteSeedInput,
  seedInputHint,
  significantCountBefore,
} from '../../../src/features/analyze/seed-input'
import { pastedReplay } from '../../../src/features/analyze/seed-link'
import { $seedInput } from '../../../src/features/analyze/sessions'
import { loadEngine } from '../../engine/engine'

beforeAll(loadEngine)
afterEach(() => $seedInput.set(''))

describe('the seed field', () => {
  it('groups text typed before the formatter loaded, once it has', async () => {
    $seedInput.set('ABCDEFGHI')
    const loading = loadSeedFormatter()
    expect(loadSeedFormatter()).toBe(loading)
    await loading
    expect($seedFormatterReady.get()).toBe(true)
    expect($seedInput.get()).toBe('ABC-DEF-GHI')
  })

  it('lets enough letters or digits submit before the formatter loads', () => {
    expect(mayCompleteSeedInput('ABCDEFGHI')).toBe(true)
    expect(mayCompleteSeedInput(' abc def ghi extra')).toBe(true)
    expect(mayCompleteSeedInput('20260101')).toBe(true)
    expect(mayCompleteSeedInput('ABCDEFGH')).toBe(false)
    expect(mayCompleteSeedInput('2026-01-0')).toBe(false)
    expect(mayCompleteSeedInput('')).toBe(false)
  })

  it('accepts only whole seed codes and daily dates', () => {
    expect(isCompleteSeedInput('ABC-DEF-GHI')).toBe(true)
    expect(isCompleteSeedInput('2026-01-01')).toBe(true)
    expect(isCompleteSeedInput('ABC-DEF')).toBe(false)
    expect(isCompleteSeedInput('2026-01')).toBe(false)
    expect(isCompleteSeedInput('abc-def-ghi')).toBe(false)
  })

  it('validates complete daily dates with the engine as the user types', () => {
    // The engine is loaded in beforeAll. Leave the one-time formatter load
    // to the test that exercises the draft typed before it resolves.
    const ready = $seedFormatterReady.get()
    $seedFormatterReady.set(true)
    try {
      expect(invalidDailyDate('2026-02-2')).toBe(false)
      expect(invalidDailyDate('2026-02-29')).toBe(true)
      expect(invalidDailyDate('2028-02-29')).toBe(false)
      expect(invalidDailyDate('1969-12-31')).toBe(true)
      expect(invalidDailyDate('1970-01-01')).toBe(false)
      expect(invalidDailyDate('AAA-AAA-AAA')).toBe(false)
    } finally {
      $seedFormatterReady.set(ready)
    }
  })

  it('counts missing letters and digits without counting the dashes', () => {
    expect(seedInputHint('abc-def')).toBe('3 more letters.')
    expect(seedInputHint('ABC-DEF-GH')).toBe('1 more letter.')
    expect(seedInputHint('2026-01-0')).toBe('1 more digit (YYYY-MM-DD).')
    expect(seedInputHint('20260101')).toBe('Daily run in UTC.')
  })

  it('keeps shared replay settings out of the ordinary seed formatter', () => {
    expect(pastedReplay('AAA-AAA-AAA')).toBeUndefined()
    expect(pastedReplay('https://example.org/no-code')).toBeNull()
    expect(pastedReplay('https://')).toBeNull()
    expect(pastedReplay('/?scout=2026-09-25')).toEqual({ seed: '2026-09-25' })
    expect(
      pastedReplay(
        '/analyze?seed=AAA-AAA-AAA&challenge=into_darkness&lore=1&trinket=mimic_tooth'
      )
    ).toEqual({
      seed: 'AAA-AAA-AAA',
      challenges: ['into_darkness'],
      lorePages: true,
      trinket: 'mimic_tooth',
    })
  })

  it('keeps the caret after the same letter once the engine regroups the text', () => {
    // Typing the fourth letter of "abcd": the engine inserts a dash first.
    const raw = 'abcd'
    const formatted = formatSeedCode(raw)
    expect(formatted).toBe('ABC-D')
    expect(
      caretAfterSignificant(formatted, significantCountBefore(raw, 4))
    ).toBe(5)
    // Editing in the middle: the caret stays after the third letter.
    expect(
      caretAfterSignificant('ABC-DEF', significantCountBefore('ABxC-DEF', 3))
    ).toBe(3)
  })

  it('counts digits for a daily date', () => {
    const raw = '202601'
    expect(formatSeedCode(raw)).toBe('2026-01')
    expect(
      caretAfterSignificant('2026-01', significantCountBefore(raw, 5))
    ).toBe(6)
  })
})
