import type { GpuTimeout } from '../../engine/gpu-protocol'
import { attachScanWorker, gpuTimedOut } from './gpu-control'
import type { SearchWorkerRequest, SearchWorkerResponse } from './protocol'
import type { SeedRange } from './traversal'

/** What a scan worker reports about its search or its filter slice. */
export type ScanMessage = Exclude<SearchWorkerResponse, GpuTimeout>

/** Scan workers, created on demand and kept for later searches. */
export class WorkerPool {
  private workers: Worker[] = []

  constructor(
    private readonly onMessage: (workerId: number, message: ScanMessage) => void
  ) {}

  /** The first `count` workers, starting any that do not exist yet. */
  ensure(count: number): Worker[] {
    const target = Math.max(1, Math.floor(count) || 1)
    while (this.workers.length < target) {
      const workerId = this.workers.length
      const worker = new Worker(new URL('./worker.ts', import.meta.url), {
        type: 'module',
      })
      worker.addEventListener(
        'message',
        ({ data }: MessageEvent<SearchWorkerResponse>) => {
          if (data.type === 'gpu:timeout') gpuTimedOut(data)
          else this.onMessage(workerId, data)
        }
      )
      this.workers.push(worker)
      attachScanWorker(worker)
    }
    return this.workers.slice(0, target)
  }

  start(queryJson: string, segments: SeedRange[][], sessionId: number) {
    this.ensure(segments.length).forEach((worker, index) => {
      worker.postMessage({
        type: 'search:start',
        queryJson,
        segments: segments[index] ?? [],
        sessionId,
      } satisfies SearchWorkerRequest)
    })
  }

  stop(sessionId: number): void {
    const message: SearchWorkerRequest = { type: 'search:stop', sessionId }
    for (const worker of this.workers) worker.postMessage(message)
  }
}
