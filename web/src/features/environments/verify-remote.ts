import type { ParsedSeed } from '../../engine/types'
import { verifyMatchesSync } from '../../engine/wasm'
import { RESULT_CAP } from '../search/coordinator-state'
import { TOTAL_SEEDS } from '../search/traversal'
import { parseMatches, type Report } from './protocol'
import type { Lease } from './ranges'

/** Bound verification by the outstanding contiguous prefix and result budget. */
export function validRemoteProgress(
  lease: Lease,
  { from, to, matches }: Extract<Report, { type: 'progress' }>
) {
  return (
    from === lease.cursor &&
    Number.isSafeInteger(from) &&
    from >= 0 &&
    Number.isSafeInteger(to) &&
    to > from &&
    to <= lease.range.endSeedExclusive &&
    to <= TOTAL_SEEDS &&
    parseMatches(matches, from, to, RESULT_CAP) !== undefined
  )
}

/**
 * Re-verifies every match reported by a remote helper locally using the
 * authoritative WASM engine so buggy or malicious helpers can never inject
 * fake seeds or wrong trinket choices into search results.
 */
export function remoteMatchesValid(
  queryJson: string,
  reported: ParsedSeed[]
): boolean {
  if (!Array.isArray(reported) || reported.length > RESULT_CAP) return false
  if (!reported.length) return true
  try {
    const verified = verifyMatchesSync(queryJson, reported)
    if (verified.length !== reported.length) return false
    return verified.every(
      (match, i) =>
        match.value === reported[i]?.value &&
        match.code === reported[i]?.code &&
        (match.selectedTrinket ?? null) ===
          (reported[i]?.selectedTrinket ?? null)
    )
  } catch {
    return false
  }
}
