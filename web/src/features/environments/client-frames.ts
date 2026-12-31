import { MAX_FRAME_BYTES } from './protocol'

const utf8 = new TextEncoder()

export function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

export function count(
  value: unknown,
  max = Number.MAX_SAFE_INTEGER
): value is number {
  return (
    typeof value === 'number' &&
    Number.isSafeInteger(value) &&
    value >= 0 &&
    value <= max
  )
}

export function parseFrame(raw: unknown) {
  if (
    typeof raw !== 'string' ||
    raw.length > MAX_FRAME_BYTES ||
    utf8.encode(raw).byteLength > MAX_FRAME_BYTES
  )
    return
  try {
    const event: unknown = JSON.parse(raw)
    if (isRecord(event) && typeof event.type === 'string') return event
  } catch {
    // Invalid JSON is handled like any other invalid frame by the caller.
  }
}

export function plainError(
  value: unknown,
  fallback = 'Could not reach the Seed Guild.'
) {
  if (typeof value !== 'string') return fallback
  return (
    value
      .slice(0, 240)
      .toWellFormed()
      .replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, ' ')
      .trim() || fallback
  )
}
