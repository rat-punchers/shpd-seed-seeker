import { describe, expect, test } from 'bun:test'
import {
  correctedCode,
  initialChoice,
  reviewChoices,
} from '../../../../src/features/analyze/screenshot/selection'

describe('reviewing a screenshot', () => {
  test('accepts nine letters with optional group separators, only', () => {
    for (const text of ['ABC-DEF-GHI', '  abcDefGhi ', 'abc def GHI'])
      expect(correctedCode(text)).toBe('ABC-DEF-GHI')
    for (const text of [
      'ABC-DEF-GH',
      'ABCD-EFG-HI',
      'ABC-DEF-GH1',
      'ABCDEFGHIJ',
      '2026-01-01',
    ])
      expect(correctedCode(text)).toBeUndefined()
  })

  test('preserves original readings, including when codes are edited to duplicates', () => {
    const original = initialChoice({ code: 'AAA-AAA-AAA', preview: 'a.png' })
    const duplicate = {
      ...initialChoice({ code: 'BBB-BBB-BBB', preview: 'b.png' }),
      text: 'aaaaaaaaa',
    }
    const invalid = { ...original, code: 'CCC-CCC-CCC', text: 'cccc' }
    const ignored = {
      ...original,
      code: 'DDD-DDD-DDD',
      text: '',
      selected: false,
    }
    const { chosen, errors } = reviewChoices([
      original,
      duplicate,
      invalid,
      ignored,
    ])
    expect(chosen).toEqual(['AAA-AAA-AAA'])
    expect([...errors.keys()]).toEqual(['BBB-BBB-BBB', 'CCC-CCC-CCC'])
    expect(duplicate.preview).toBe('b.png')
  })

  test('only includes selected corrections in reading order', () => {
    const choices = ['AAA-AAA-AAA', 'BBB-BBB-BBB', 'CCC-CCC-CCC'].map((code) =>
      initialChoice({ code, preview: '' })
    )
    const { chosen, errors } = reviewChoices(
      choices.map((choice, i) => ({
        ...choice,
        text: i === 2 ? 'AAa AAa AAa' : choice.text,
        selected: i !== 0,
      }))
    )
    expect(chosen).toEqual(['BBB-BBB-BBB', 'AAA-AAA-AAA'])
    expect(errors.size).toBe(0)
  })
})
