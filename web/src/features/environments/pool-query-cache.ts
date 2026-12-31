import { MAX_POOL_QUERY_BYTES } from './pool-protocol'

export const MAX_CACHED_QUERIES = 256
export const MAX_CACHED_QUERY_BYTES = 4 * 1024 * 1024
const utf8 = new TextEncoder()

/** Promote hits without recounting the cache. Keep the active job pinned. */
export function cachePoolQuery(
  queries: Map<string, string>,
  jobId: string,
  queryJson?: string,
  activeJobId?: string,
  max = MAX_CACHED_QUERIES
): string | undefined {
  const text = queryJson === undefined ? queries.get(jobId) : queryJson
  if (
    typeof text !== 'string' ||
    !text ||
    text.length > MAX_POOL_QUERY_BYTES ||
    utf8.encode(text).byteLength > MAX_POOL_QUERY_BYTES
  )
    return
  queries.delete(jobId)
  queries.set(jobId, text)
  let bytes = 0
  // At up to 64 entries the per-query limit alone implies the byte budget.
  if (
    queryJson !== undefined &&
    queries.size * MAX_POOL_QUERY_BYTES > MAX_CACHED_QUERY_BYTES
  ) {
    for (const query of queries.values()) bytes += utf8.encode(query).byteLength
  }
  for (const [key, query] of queries) {
    if (
      queries.size <= Math.min(max, MAX_CACHED_QUERIES) &&
      bytes <= MAX_CACHED_QUERY_BYTES
    )
      break
    if (key === jobId || key === activeJobId) continue
    queries.delete(key)
    if (bytes) bytes -= utf8.encode(query).byteLength
  }
  return text
}
