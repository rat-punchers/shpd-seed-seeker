import type { ParsedSeed } from '../../engine/types'
import { verifyMatchesSync } from '../../engine/wasm'

/**
 * Re-verifies every match reported by a remote helper locally using the
 * authoritative WASM engine so buggy or malicious helpers can never inject
 * fake seeds or wrong trinket choices into search results.
 */
export function remoteMatchesValid(
  queryJson: string,
  reported: ParsedSeed[]
): boolean {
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
