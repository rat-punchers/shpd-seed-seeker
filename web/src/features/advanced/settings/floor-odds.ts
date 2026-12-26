import type { AnalysisResult, QueryDocument } from '../../../engine/types'
import { analyzeQuery } from '../../../engine/wasm'
import { oddsLabel } from '../../../shared/format'
import { MAX_DEPTH } from '../../query/query'
import { endpoints } from './regions'

export interface FloorOdds {
  label: string
  reason?: string
}

/** An invalid limit (e.g. below a required room) and a proven impossibility
 * both block that shortcut. An unknown probability is still searchable. */
export function floorOdds(result: AnalysisResult): FloorOdds {
  if (!result.valid) return { label: 'Unavailable', reason: result.error }
  if (result.impossible)
    return {
      label: 'Impossible',
      reason: result.notes[0] ?? 'No seed matches.',
    }
  const chance = result.probability
  if (chance === null) return { label: 'Unknown' }
  if (chance <= 0) return { label: '≈ 0' }
  return { label: oddsLabel(chance) }
}

/** The same serialized query with only its global floor limit changed. */
export async function compareFloors(json: string) {
  const query: QueryDocument = JSON.parse(json)
  const results: FloorOdds[] = []
  for (const { depth } of endpoints) {
    const next = {
      ...query,
      max_depth: depth === MAX_DEPTH ? undefined : depth,
    }
    results.push(floorOdds(await analyzeQuery(JSON.stringify(next))))
  }
  return results
}
