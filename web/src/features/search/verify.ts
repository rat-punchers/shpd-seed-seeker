import type { QueryDocument } from '../../engine/types'
import { initEngine } from '../../engine/wasm'
import { controller } from '../environments/controller'
import type { CoordinatorState } from './coordinator-state'
import { fanOutFilter, filterChunkCount, poolBySource } from './filter'
import type { WorkerPool } from './pool'

/** Keep the retained pool on this device. A remote-only resume already
 * has verified results for this exact query. Changing the query needs one
 * local worker to recheck saved recipes before distributing new ranges. */
export async function verifyRetained(
  pool: WorkerPool,
  previous: CoordinatorState,
  query: QueryDocument,
  queryJson: string,
  workerCount: number,
  sameQuery: boolean
) {
  const { status, local } = controller.state
  // Ensure the local WASM engine is ready to re-verify remote helper matches.
  const engineReady = status !== 'standalone' ? initEngine() : undefined
  if (!local && sameQuery) {
    await engineReady
    return previous.matches
  }
  const filtering = Promise.all(
    [...poolBySource(previous.target, query)].map(([source, entries]) =>
      fanOutFilter(
        pool.ensure(filterChunkCount(entries.length, local ? workerCount : 1)),
        queryJson,
        entries,
        source
      )
    )
  )
  const [parts] = await Promise.all([filtering, engineReady])
  return parts.flat().sort((a, b) => a.value - b.value)
}
