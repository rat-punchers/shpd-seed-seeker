// Pure TypeScript port of `crates/seedfinder-core/src/seed.rs::format_input`
// and Gregorian daily date validation for synchronous keystroke handling on
// the native host without loading `seedfinder_bg.wasm`.

const DAILY_DATE = /^\d{4}-\d{2}-\d{2}$/

const isAsciiDigit = (code: number): boolean => code >= 48 && code <= 57

const isAsciiLetter = (code: number): boolean =>
  (code >= 65 && code <= 90) || (code >= 97 && code <= 122)

/**
 * Detects seed codes or daily dates from the first ASCII alphanumeric char,
 * matching `seedfinder_core::seed::format_input` byte-for-byte.
 */
export function formatSeedInput(input: string): string {
  let firstAlnum: number | undefined
  for (let i = 0; i < input.length; i++) {
    const code = input.charCodeAt(i)
    if (isAsciiDigit(code) || isAsciiLetter(code)) {
      firstAlnum = code
      break
    }
  }
  if (firstAlnum !== undefined && isAsciiDigit(firstAlnum)) {
    let output = ''
    let count = 0
    for (let i = 0; i < input.length && count < 8; i++) {
      const code = input.charCodeAt(i)
      if (!isAsciiDigit(code)) continue
      if (count === 4 || count === 6) output += '-'
      output += String.fromCharCode(code)
      count++
    }
    return output
  }
  let output = ''
  let count = 0
  for (let i = 0; i < input.length && count < 9; i++) {
    const code = input.charCodeAt(i)
    if (!isAsciiLetter(code)) continue
    if (count === 3 || count === 6) output += '-'
    output += String.fromCharCode(code >= 97 ? code - 32 : code)
    count++
  }
  return output
}

function monthDays(year: number, month: number): number {
  if (month === 4 || month === 6 || month === 9 || month === 11) return 30
  if (month === 2) {
    return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28
  }
  return 31
}

/** Validates a canonical Gregorian UTC daily date in 1970-01-01..=9999-12-31. */
export function isValidDailyDate(value: string): boolean {
  if (!DAILY_DATE.test(value)) return false
  const year = Number(value.slice(0, 4))
  const month = Number(value.slice(5, 7))
  const day = Number(value.slice(8, 10))
  if (year < 1970 || year > 9999) return false
  if (month < 1 || month > 12) return false
  return day >= 1 && day <= monthDays(year, month)
}
