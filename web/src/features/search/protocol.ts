import type { GpuScanRequest, GpuTimeout } from '../../engine/gpu-protocol'
import type { ParsedSeed } from '../../engine/types'
import type { SeedRange } from './traversal'

export type SearchWorkerRequest =
  | GpuScanRequest
  | {
      type: 'search:start'
      queryJson: string
      segments: SeedRange[]
      sessionId: number
      /** Cluster assignments have their own IDs but share one GPU query. */
      gpuSessionId?: number
    }
  | { type: 'search:stop'; sessionId: number }
  | {
      type: 'filter'
      queryJson: string
      baseQueryJson: string
      seeds: number[]
      trinkets?: (string | null)[]
      requestId: number
    }

/** Progress is reported per assigned segment: `scanned[i]` seeds at the
 * front of segment `i` have been tested. A cumulative count would misplace
 * the untested tail of a segment the session abandoned at its result cap. */
export type SearchWorkerResponse =
  | GpuTimeout
  | {
      type: 'search:progress'
      sessionId: number
      scanned: number[]
      matches: ParsedSeed[]
    }
  | { type: 'search:stopped'; sessionId: number; scanned: number[] }
  | { type: 'search:done'; sessionId: number; scanned: number[] }
  | { type: 'search:error'; sessionId: number; error: string }
  | { type: 'filter:result'; requestId: number; resultJson: string }
  | { type: 'filter:error'; requestId: number; error: string }
