import type { GpuTimeout } from '../../engine/gpu-protocol'
import { attachScanWorker, gpuTimedOut } from './gpu-control'
import type { SearchWorkerRequest, SearchWorkerResponse } from './protocol'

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

  broadcast(message: SearchWorkerRequest): void {
    for (const worker of this.workers) worker.postMessage(message)
  }
}
