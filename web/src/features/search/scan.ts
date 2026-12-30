// A scan worker's search: tests its segments seed by seed, or only the seeds
// the GPU kept, and reports how far it got.
import type { SearchSession } from '../../engine/pkg/seedfinder.js'
import type { SearchAdvance } from '../../engine/types'
import { FIRST_CHUNK, nextChunk } from './chunk'
import type { SearchWorkerRequest, SearchWorkerResponse } from './protocol'
import type { ScreenedWindows } from './screened-windows'

export type ScanSession = Pick<
  SearchSession,
  'advance' | 'advance_screened' | 'free'
>

export interface ScanContext {
  openSession: (
    queryJson: string,
    startSeed: number,
    endSeedExclusive: number
  ) => ScanSession
  windows: ScreenedWindows
  post: (message: SearchWorkerResponse) => void
  /** Lets waiting messages in, such as a stop. */
  yieldToMessages: () => Promise<void>
  /** Whether the worker still runs this search. */
  current: () => boolean
  stopped: () => boolean
}

export async function runScan(
  message: Extract<SearchWorkerRequest, { type: 'search:start' }>,
  context: ScanContext
): Promise<void> {
  const { windows, post, yieldToMessages } = context
  const sessionId = message.sessionId
  const scanned = message.segments.map(() => 0)
  // The first chunk reports at once, so progress shows without a delay.
  let lastPosted = Number.NEGATIVE_INFINITY
  let chunk = FIRST_CHUNK
  // Counted in seeds the GPU kept. Counting the ones it ruled out would grow
  // `chunk` to its limit, and the next plain `advance` could block a stop.
  let keptChunk = FIRST_CHUNK
  let pendingMatches: SearchAdvance['matches'] = []
  const flush = () => {
    post({
      type: 'search:progress',
      sessionId,
      scanned: [...scanned],
      matches: pendingMatches,
    })
    pendingMatches = []
  }
  const active = () => !context.stopped() && context.current()
  try {
    for (const [segmentIndex, segment] of message.segments.entries()) {
      if (!active()) break
      windows.clear()
      const scannedOf = () => scanned[segmentIndex] ?? 0
      while (
        segment.startSeed + scannedOf() < segment.endSeedExclusive &&
        active()
      ) {
        const offset = scannedOf()
        const search = context.openSession(
          message.queryJson,
          segment.startSeed + offset,
          segment.endSeedExclusive
        )
        try {
          let tested = 0
          while (active()) {
            const cursor = segment.startSeed + offset + tested
            const kept = windows.take(cursor, keptChunk)
            // Ask before testing, so the GPU works while this chunk runs.
            windows.request(
              message.gpuSessionId ?? sessionId,
              cursor + (kept?.count ?? chunk),
              segment.endSeedExclusive
            )
            const began = performance.now()
            const advance = JSON.parse(
              kept
                ? search.advance_screened(kept.offsets, kept.count)
                : search.advance(chunk)
            ) as SearchAdvance
            const now = performance.now()
            if (kept)
              keptChunk = nextChunk(keptChunk, kept.offsets.length, now - began)
            else chunk = nextChunk(chunk, advance.tested - tested, now - began)
            tested = advance.tested
            scanned[segmentIndex] = offset + advance.tested
            pendingMatches.push(...advance.matches)
            if (now - lastPosted >= 100) {
              flush()
              lastPosted = now
            }
            // "completed" also fires when the session hits its own result cap
            // before reaching the end of the segment; the per-segment scanned
            // count keeps the untested tail attributable either way.
            if (advance.state === 'completed') break
            await yieldToMessages()
          }
        } finally {
          search.free()
        }
        flush()
        await yieldToMessages()
        if (scannedOf() === offset) break
      }
    }
    if (!context.current()) return
    flush()
    if (context.stopped()) post({ type: 'search:stopped', sessionId, scanned })
    else post({ type: 'search:done', sessionId, scanned })
  } catch (error) {
    // Preserve discoveries made since the last progress report.
    flush()
    post({
      type: 'search:error',
      sessionId,
      error: error instanceof Error ? error.message : String(error),
    })
  }
}
