import type { ParsedSeed } from '../../engine/types'
import { RESULT_CAP } from '../search/coordinator-state'
import type { Report } from './protocol'

const MAX_REPORT_BYTES = 400 * 1024
const REPORT_OVERHEAD_BYTES = 160
const utf8 = new TextEncoder()

/** Splits progress with many matches into contiguous reports the host takes. */
export function* progressFrames(
  job: number,
  from: number,
  to: number,
  matches: ParsedSeed[]
): Generator<Report> {
  let cursor = from
  let index = 0
  do {
    const chunk: ParsedSeed[] = []
    let bytes = REPORT_OVERHEAD_BYTES
    while (index < matches.length && chunk.length < RESULT_CAP) {
      const entry = matches[index]
      if (!entry) break
      const size = utf8.encode(JSON.stringify(entry)).byteLength + 1
      if (chunk.length > 0 && bytes + size > MAX_REPORT_BYTES) break
      chunk.push(entry)
      bytes += size
      index++
    }
    const last = chunk[chunk.length - 1]
    const next = matches[index]
    const canSplit =
      last !== undefined &&
      next !== undefined &&
      last.value + 1 > cursor &&
      last.value + 1 <= next.value &&
      last.value + 1 < to
    const end = canSplit ? last.value + 1 : to
    yield { type: 'progress', job, from: cursor, to: end, matches: chunk }
    cursor = end
  } while (index < matches.length)
}
