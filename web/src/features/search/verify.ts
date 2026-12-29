import type { QueryDocument } from '../../engine/types'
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
  const { local } = controller.state
  if (!local && sameQuery) return previous.matches
  const parts = await Promise.all(
    [...poolBySource(previous.target, query)].map(([source, entries]) =>
      fanOutFilter(
        pool.ensure(filterChunkCount(entries.length, local ? workerCount : 1)),
        queryJson,
        entries,
        source
      )
    )
  )
  return parts.flat().sort((a, b) => a.value - b.value)
}
