// Messages between the page, the GPU worker (./gpu.worker.ts) and the scan
// workers (features/search/worker.ts), which talk to the GPU worker directly
// over a MessagePort. The visual tests' fake GPU worker speaks it too.

/** What the GPU does for one search. */
export type GpuState =
  | 'off'
  | 'starting'
  | 'active'
  | 'idle'
  | 'failed'
  | 'unavailable'

const GPU_REASONS = [
  'noFilters',
  'lowGain',
  'noAdapter',
  'softwareOnly',
  'initFailed',
  'checkFailed',
  'deviceLost',
  'timedOut',
] as const

/** Why the GPU is idle, unavailable or failed; null in every other state. */
export type GpuReason = (typeof GPU_REASONS)[number]

export const isGpuReason = (value: unknown): value is GpuReason =>
  (GPU_REASONS as readonly unknown[]).includes(value)

/** The GPU itself, as `GpuScreen.info()` describes it. */
export interface GpuInfo {
  state: 'ready' | 'unavailable' | 'failed' | 'unknown'
  reason: GpuReason | null
  deviceName: string | null
  /** For bug reports; never shown. */
  backend: string | null
}

export const UNKNOWN_GPU: GpuInfo = {
  state: 'unknown',
  reason: null,
  deviceName: null,
  backend: null,
}

/** The other end of `port` goes to a scan worker. */
export type GpuWorkerRequest =
  | { type: 'gpu:port'; port: MessagePort }
  | { type: 'gpu:prepare'; sessionId: number; queryJson: string }
  | { type: 'gpu:end'; sessionId: number }

export type GpuWorkerResponse =
  | { type: 'gpu:info'; info: GpuInfo }
  | {
      type: 'gpu:status'
      sessionId: number
      state: GpuState
      reason: GpuReason | null
    }

/** Page to scan worker. `on` holds while the GPU screens for `sessionId`; a
 * worker scanning for any other session does not ask it. */
export type GpuScanRequest =
  | { type: 'gpu:port'; port: MessagePort }
  | { type: 'gpu:mode'; on: true; sessionId: number }
  | { type: 'gpu:mode'; on: false }

/** Scan worker to page: the GPU worker left a window unanswered. */
export interface GpuTimeout {
  type: 'gpu:timeout'
  sessionId: number
}

/** Scan worker to GPU worker: which of these seeds could match? */
export interface ScreenRequest {
  type: 'screen'
  id: number
  sessionId: number
  startSeed: number
  count: number
}

/** `offsets` are ascending and relative to the request's `startSeed`. */
export type ScreenResponse =
  | { type: 'screened'; id: number; offsets: Uint32Array }
  | { type: 'failed'; id: number }

/** How long the GPU may take to answer one window. */
export const SCREEN_TIMEOUT_MS = 5_000

/** Whether this browser has WebGPU at all; it says nothing about the GPU. */
export const hasWebGpu = (): boolean =>
  typeof navigator !== 'undefined' &&
  Boolean((navigator as { gpu?: unknown }).gpu)
