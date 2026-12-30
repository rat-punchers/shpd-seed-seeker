import type { ParsedSeed, QueryDocument } from '../../engine/types'
import type { TargetState } from './coordinator-state'
import type { SearchWorkerRequest, SearchWorkerResponse } from './protocol'

/** Smallest filter slice worth its own worker: re-verifying a seed means
 * generating its world in full, but below this many seeds the fan-out
 * overhead outweighs the generation time saved. */
const MIN_FILTER_CHUNK = 16

type FilterReply = Extract<
  SearchWorkerResponse,
  { type: 'filter:result' | 'filter:error' }
>

let nextRequestId = 0
const pending = new Map<
  number,
  { resolve: (value: ParsedSeed[]) => void; reject: (reason: Error) => void }
>()

/**
 * The retained pool grouped by the query document each seed was found with
 * (JSON), so every seed is re-verified against its own base query.
 */
export function poolBySource(
  pool: TargetState | undefined,
  query: QueryDocument
): Map<string, ParsedSeed[]> {
  const groups = new Map<string, ParsedSeed[]>()
  const queryJson = JSON.stringify(query)
  const rediscovered =
    pool?.rediscovered?.queryJson === queryJson
      ? pool.rediscovered.matches
      : undefined
  for (const seed of pool?.matches ?? []) {
    const confirmed = rediscovered?.[seed.value]
    const source = confirmed
      ? queryJson
      : JSON.stringify(pool?.sources?.[seed.value] ?? pool?.query ?? query)
    const entries = groups.get(source) ?? []
    entries.push(confirmed ?? seed)
    groups.set(source, entries)
  }
  return groups
}

/** How many filter slices a seed set gets on a pool of `workerCount`. */
export function filterChunkCount(seeds: number, workerCount: number): number {
  const poolSize = Math.max(1, Math.floor(workerCount) || 1)
  return Math.min(poolSize, Math.max(1, Math.ceil(seeds / MIN_FILTER_CHUNK)))
}

/**
 * Re-verifies seeds against a query across the given workers, resolving with
 * the matching seeds in input order. The scan pool sits idle during a
 * refine's filter phase, so the set fans out over the same workers the
 * resumed scan will use. Chunks are contiguous slices, so concatenating the
 * results preserves input order.
 */
export function fanOutFilter(
  workers: Worker[],
  queryJson: string,
  seeds: ParsedSeed[],
  baseQueryJson: string
): Promise<ParsedSeed[]> {
  if (seeds.length === 0) return Promise.resolve([])
  const chunkSize = Math.ceil(seeds.length / workers.length)
  const requests = workers.map(async (worker, index) => {
    const chunk = seeds.slice(index * chunkSize, (index + 1) * chunkSize)
    // WASM takes choices for the entire batch or none. A legacy seed without
    // a saved choice must not discard a neighbour's explicit ID or null.
    const send = (batch: ParsedSeed[]) =>
      new Promise<ParsedSeed[]>((resolve, reject) => {
        const requestId = ++nextRequestId
        pending.set(requestId, { resolve, reject })
        worker.postMessage({
          type: 'filter',
          queryJson,
          baseQueryJson,
          seeds: batch.map((match) => match.value),
          ...(batch[0]?.selectedTrinket !== undefined
            ? { trinkets: batch.map((match) => match.selectedTrinket ?? null) }
            : {}),
          requestId,
        } satisfies SearchWorkerRequest)
      })
    const legacy = chunk.filter((seed) => seed.selectedTrinket === undefined)
    if (!legacy.length || legacy.length === chunk.length) return send(chunk)
    const saved = chunk.filter((seed) => seed.selectedTrinket !== undefined)
    const parts = await Promise.all([send(saved), send(legacy)])
    const kept = new Map(parts.flat().map((seed) => [seed.value, seed]))
    return chunk.flatMap((seed) => kept.get(seed.value) ?? [])
  })
  return Promise.all(requests).then((parts) => parts.flat())
}

/** Settles the filter request a worker reply answers. */
export function answerFilter(message: FilterReply): void {
  const request = pending.get(message.requestId)
  if (!request) return
  pending.delete(message.requestId)
  if (message.type === 'filter:error') request.reject(new Error(message.error))
  else request.resolve(JSON.parse(message.resultJson) as ParsedSeed[])
}
