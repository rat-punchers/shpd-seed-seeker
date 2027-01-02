// A scan worker's view of the GPU: which seeds ahead of it are worth testing.
import {
  type GpuScanRequest,
  SCREEN_TIMEOUT_MS,
  type ScreenRequest,
  type ScreenResponse,
} from '../../engine/gpu-protocol'

export const FIRST_WINDOW = 65_536
/** The most one GPU dispatch holds (`MAX_DISPATCH`). */
export const MAX_WINDOW = 4_194_240
/** The longest one window should take, to screen or to check. */
const TARGET_WINDOW_MS = 1_000

/** A screened stretch of seeds; `offsets` count from `start`. */
interface ScreenedWindow {
  start: number
  end: number
  offsets: Uint32Array
  /** How many offsets lie before the scan's position. */
  passed: number
  begunAt?: number
}

/** The next seeds to test: `offsets` and `count` start at the cursor. */
export interface ScreenedChunk {
  offsets: Uint32Array
  count: number
}

export interface WindowTimes {
  /** The scan ran out of screened seeds since the last request. */
  ranDry: boolean
  answerMs: number
  checkMs: number
}

/** Larger windows while the scan outruns the GPU, smaller ones once either
 * side takes too long over a window. */
export function nextWindowSize(size: number, times: WindowTimes): number {
  if (times.answerMs === 0) return size
  const slowest = Math.max(times.answerMs, times.checkMs, 1)
  const factor = Math.min(times.ranDry ? 2 : 1, TARGET_WINDOW_MS / slowest)
  return Math.max(FIRST_WINDOW, Math.min(MAX_WINDOW, Math.round(size * factor)))
}

/**
 * Asks the GPU worker about the seeds ahead and hands out its answers. It
 * never waits: with nothing screened the scan tests every seed itself, and an
 * answer that arrives later loses the seeds already passed.
 */
export class ScreenedWindows {
  private port: MessagePort | undefined
  /** The session the GPU screens for, if any. */
  private screening: number | undefined
  private windows: ScreenedWindow[] = []
  private pending: (ScreenRequest & { sentAt: number }) | undefined
  private lastId = 0
  private size = FIRST_WINDOW
  private times: WindowTimes = { ranDry: false, answerMs: 0, checkMs: 0 }

  constructor(private readonly onTimeout: (sessionId: number) => void) {}

  receive(message: GpuScanRequest): void {
    this.clear()
    if (message.type === 'gpu:mode') {
      this.screening = message.on ? message.sessionId : undefined
      return
    }
    this.port?.close()
    this.port = message.port
    this.port.onmessage = (event: MessageEvent<ScreenResponse>) =>
      this.answered(event.data)
  }

  /** Forgets every window, and the answer to any request still open. */
  clear(): void {
    this.windows = []
    this.pending = undefined
  }

  private answered(message: ScreenResponse): void {
    const { pending } = this
    if (!pending || pending.id !== message.id) return
    this.pending = undefined
    if (message.type === 'failed') {
      // The page hears why from the GPU worker, and says when to ask again.
      this.screening = undefined
      return
    }
    this.times.answerMs = performance.now() - pending.sentAt
    this.windows.push({
      start: pending.startSeed,
      end: pending.startSeed + pending.count,
      offsets: message.offsets,
      passed: 0,
    })
  }

  /** The next seeds at `cursor`, holding at most `limit` to test; undefined
   * when the GPU has not answered for them. */
  take(cursor: number, limit: number): ScreenedChunk | undefined {
    const now = performance.now()
    let current = this.windows[0]
    while (current && current.end <= cursor) {
      if (current.begunAt !== undefined)
        this.times.checkMs = now - current.begunAt
      this.windows.shift()
      current = this.windows[0]
    }
    if (!current || current.start > cursor) {
      this.times.ranDry = true
      return undefined
    }
    current.begunAt ??= now
    const { start, end, offsets } = current
    const position = cursor - start
    // Only the cursor says what was tested: a session that reaches its result
    // cap stops inside a chunk, and the rest of that chunk comes up again.
    while ((offsets[current.passed] ?? position) < position) current.passed += 1
    const from = current.passed
    const next = offsets[from + limit]
    return {
      offsets: offsets.slice(from, from + limit).map((at) => at - position),
      count: (next === undefined ? end : start + next) - cursor,
    }
  }

  /** Asks about the seeds from `next` on, or after the last window, unless a
   * request is open or enough is screened already. */
  request(sessionId: number, next: number, end: number): void {
    if (this.pending) {
      if (performance.now() - this.pending.sentAt < SCREEN_TIMEOUT_MS) return
      this.clear()
      this.screening = undefined
      this.onTimeout(sessionId)
    }
    if (this.screening !== sessionId || !this.port || this.windows.length > 1)
      return
    const startSeed = Math.max(next, this.windows.at(-1)?.end ?? next)
    if (startSeed >= end) return
    this.size = nextWindowSize(this.size, this.times)
    this.times.ranDry = false
    const request: ScreenRequest = {
      type: 'screen',
      id: ++this.lastId,
      sessionId,
      startSeed,
      count: Math.min(this.size, end - startSeed),
    }
    this.pending = { ...request, sentAt: performance.now() }
    this.port.postMessage(request)
  }
}
