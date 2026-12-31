export const MAX_POOL_QUERY_BYTES = 65_536
const utf8 = new TextEncoder()
const forbidden = new Set(['__proto__', 'constructor', 'prototype'])

export class QueryError extends Error {}

export function check(ok: unknown, message = 'Invalid query'): asserts ok {
  if (!ok) throw new QueryError(message)
}

export function checkQueryLength(text: string) {
  check(
    text.length <= MAX_POOL_QUERY_BYTES &&
      utf8.encode(text).length <= MAX_POOL_QUERY_BYTES,
    'Query exceeds 64 KiB limit'
  )
}

/** Decode a restricted JSON document without losing duplicate keys or number spelling. */
export function parseQueryJson(raw: unknown): unknown {
  check(typeof raw === 'string' && raw.length, 'Query is required')
  const text = raw
  checkQueryLength(text)
  check(text.isWellFormed() && !text.startsWith('\uFEFF'), 'Invalid query text')
  let i = 0
  const uint = /0|[1-9][0-9]*/y

  function whitespace() {
    while (i < text.length && /[ \r\n\t]/.test(text.charAt(i))) i++
  }

  function take(token: string) {
    whitespace()
    if (!text.startsWith(token, i)) return false
    i += token.length
    return true
  }

  function string(): string {
    check(take('"'))
    const start = i - 1
    while (i < text.length) {
      const c = text[i++]
      if (c === '\\') i++
      if (c !== '"') continue
      // Only delegate unescaping a single, already delimited string token.
      const value: string = JSON.parse(text.slice(start, i))
      check(value.isWellFormed(), 'Invalid Unicode escape')
      return value
    }
    throw new QueryError('Unterminated query string')
  }

  function value(depth: number): unknown {
    if (take('{')) {
      check(depth < 8, 'Query is too deeply nested')
      const result: Record<string, unknown> = Object.create(null)
      if (take('}')) return result
      do {
        const key = string()
        check(
          !forbidden.has(key) && !Object.hasOwn(result, key),
          'Invalid or duplicate field'
        )
        check(take(':'))
        result[key] = value(depth + 1)
      } while (take(','))
      check(take('}'))
      return result
    }
    if (take('[')) {
      check(depth < 8, 'Query is too deeply nested')
      const result: unknown[] = []
      if (take(']')) return result
      do {
        result.push(value(depth + 1))
      } while (take(','))
      check(take(']'))
      return result
    }
    if (text[i] === '"') return string()
    if (take('true')) return true
    if (take('false')) return false
    // A fraction, exponent or leading zero leaves a non-delimiter behind.
    uint.lastIndex = i
    const digits = uint.exec(text)
    check(digits, 'Expected a query value or unsigned integer')
    i = uint.lastIndex
    const number = Number(digits[0])
    check(Number.isSafeInteger(number), 'Integer out of range')
    return number
  }

  const result = value(0)
  whitespace()
  check(i === text.length, 'Trailing data in query')
  return result
}

/** Only objects from parseQueryJson have the null prototype required here. */
export function object(value: unknown, fields?: readonly string[]) {
  check(
    value !== null &&
      typeof value === 'object' &&
      Object.getPrototypeOf(value) === null,
    'Expected an object'
  )
  if (fields)
    check(
      Object.keys(value).every((key) => fields.includes(key)),
      'Unknown query field'
    )
  return value as Record<string, unknown>
}

export function list(value: unknown, max: number, min = 0): unknown[] {
  check(
    Array.isArray(value) && value.length >= min && value.length <= max,
    'Invalid query list'
  )
  return value
}

export function integer(value: unknown, min: number, max: number): number {
  check(
    typeof value === 'number' &&
      Number.isInteger(value) &&
      value >= min &&
      value <= max,
    'Integer out of range'
  )
  return value
}

export function flag(value: unknown, fallback = false) {
  if (value === undefined) return fallback
  check(typeof value === 'boolean', 'Expected a boolean')
  return value
}

export function catalogId<T extends string>(
  value: unknown,
  ids: readonly T[]
): T {
  check(
    typeof value === 'string' && ids.includes(value as T),
    'Unknown catalog ID'
  )
  return value as T
}
