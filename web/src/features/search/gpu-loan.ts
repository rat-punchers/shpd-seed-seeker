import type { GpuTimeout } from '../../engine/gpu-protocol'
import type { GpuLoan } from './gpu'
import {
  attachScanWorker,
  changeGpuLoan,
  detachScanWorker,
  gpuTimedOut,
  releaseGpu,
} from './gpu-control'

/** The GPU as a helper sees it. Headless helpers and tests do without one. */
export interface HelperGpu {
  attach: (worker: Worker) => void
  detach: (worker: Worker) => void
  /** Asks for the GPU to screen for `queryJson`. Returns the `gpuSessionId`
   * of every scan with that query. Never waits for the GPU. */
  use: (queryJson: string) => number
  timedOut: (message: GpuTimeout) => void
  /** There is no work for now. */
  rest: () => void
  /** Helping ended. */
  close: () => void
}

let lastId = 0

/**
 * Borrows this page's GPU for someone else's search, under the same switch and
 * checks as Find. Find takes it back whenever it searches.
 *
 * Packets and leases with the same query share one session, so setup outlives
 * them. A setup that another query interrupts still runs to its end, and the
 * GPU worker remembers its decision: short jobs that take turns each set up
 * once.
 */
export class BorrowedGpu implements HelperGpu {
  private loan: GpuLoan | undefined

  attach = attachScanWorker
  detach = detachScanWorker
  timedOut = gpuTimedOut

  use(queryJson: string): number {
    if (this.loan?.queryJson === queryJson) return this.loan.id
    const next = { id: --lastId, queryJson }
    const previous = this.loan
    this.loan = next
    changeGpuLoan(previous, next)
    return next.id
  }

  rest(): void {
    const { loan } = this
    this.loan = undefined
    if (loan) changeGpuLoan(loan)
  }

  close(): void {
    this.rest()
    releaseGpu()
  }
}
