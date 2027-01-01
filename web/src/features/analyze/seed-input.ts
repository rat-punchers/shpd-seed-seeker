// The engine's `format_seed_code` groups the seed field's
// text; these helpers keep the caret where the user typed. The engine loads
// on first use of the field, not at startup.
import { isNativeHost } from '../../engine/native-host'
import { isValidDailyDate } from '../../engine/seed-format'
import {
  formatSeedCode,
  initEngine,
  parseSeedCodeSync,
} from '../../engine/wasm'
import { AppStore } from '../../shared/store/persistent'
import { $seedInput } from './sessions'

const SEED_CODE = /^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/
const DAILY_DATE = /^\d{4}-\d{2}-\d{2}$/

/** True once the engine module is loaded, so formatting can run. */
export const $seedFormatterReady = new AppStore(false)

let loading: Promise<void> | undefined

/**
 * Loads the engine for the seed formatter and groups the text typed so far;
 * safe to call more than once.
 */
export function loadSeedFormatter(): Promise<void> {
  loading ??= initEngine().then(
    () => {
      const draft = $seedInput.get()
      $seedInput.set(
        typeof draft === 'string'
          ? formatSeedCode(draft)
          : { ...draft, seed: formatSeedCode(draft.seed) }
      )
      $seedFormatterReady.set(true)
    },
    (error: unknown) => {
      loading = undefined
      throw error
    }
  )
  return loading
}

/** A whole seed code (`ABC-DEF-GHI`) or daily date (`YYYY-MM-DD`). */
export function isCompleteSeedInput(value: string): boolean {
  return SEED_CODE.test(value) || DAILY_DATE.test(value)
}

/** The shared engine validates complete dates while the field is editable. */
export function invalidDailyDate(value: string): boolean {
  if (!DAILY_DATE.test(value)) return false
  if (isNativeHost()) return !isValidDailyDate(value)
  if (!$seedFormatterReady.get()) return false
  try {
    parseSeedCodeSync(value)
    return false
  } catch {
    return true
  }
}

export function seedInputHint(value: string): string {
  const kind = kindOf(value)
  if (!kind) return 'Nine letters, YYYY-MM-DD or a seed link.'
  const daily = kind === 'daily'
  const left = (daily ? 8 : 9) - significantCountBefore(value, value.length)
  if (left < 1) return daily ? 'Daily run in UTC.' : 'Seed code complete.'
  const unit = daily ? 'digit' : 'letter'
  return `${left} more ${unit}${left === 1 ? '' : 's'}${daily ? ' (YYYY-MM-DD)' : ''}.`
}

/**
 * Before the formatter loads: whether `raw` has enough letters or digits to
 * format into a whole seed. The formatted text decides once it has.
 */
export function mayCompleteSeedInput(raw: string): boolean {
  const kind = kindOf(raw)
  const count = significantCountBefore(raw, raw.length)
  return kind === 'code' ? count >= 9 : kind === 'daily' && count >= 8
}

/** Letters start a seed code and digits a daily date, as the formatter decides. */
function kindOf(raw: string): 'code' | 'daily' | undefined {
  const first = raw.match(/[A-Za-z0-9]/)?.[0]
  if (!first) return undefined
  return /[A-Za-z]/.test(first) ? 'code' : 'daily'
}

/** Characters that survive formatting, before the caret. */
export function significantCountBefore(raw: string, cursor: number): number {
  const before = raw.slice(0, Math.max(0, cursor))
  const kind = kindOf(raw)
  if (kind === 'code') return before.replace(/[^A-Za-z]/g, '').length
  if (kind === 'daily') return before.replace(/\D/g, '').length
  return 0
}

/** The caret offset in `formatted` just after its `count`-th significant character. */
export function caretAfterSignificant(
  formatted: string,
  count: number
): number {
  if (count <= 0) return 0
  let seen = 0
  for (let index = 0; index < formatted.length; index++) {
    if (formatted[index] === '-') continue
    seen += 1
    if (seen === count) return index + 1
  }
  return formatted.length
}
