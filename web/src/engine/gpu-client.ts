import type {
  GpuScanRequest,
  GpuWorkerRequest,
  GpuWorkerResponse,
} from './gpu-protocol'

/**
 * The page's side of the GPU worker: starts and ends it, and connects every
 * scan worker to it with a port of its own.
 */
export class GpuClient {
  private worker: Worker | undefined
  private readonly scanWorkers: Worker[] = []
  private screening = false

  constructor(
    private readonly onMessage: (message: GpuWorkerResponse) => void,
    private readonly onCrash: () => void
  ) {}

  /** Starts the worker, which loads the GPU package and reports the GPU. */
  start(): void {
    if (this.worker) return
    const worker = new Worker(new URL('./gpu.worker.ts', import.meta.url), {
      type: 'module',
    })
    this.worker = worker
    // A terminated worker's last messages can still arrive.
    worker.addEventListener(
      'message',
      (event: MessageEvent<GpuWorkerResponse>) => {
        if (this.worker === worker) this.onMessage(event.data)
      }
    )
    worker.addEventListener('error', (event) => {
      event.preventDefault()
      if (this.worker === worker) this.onCrash()
    })
    for (const scanWorker of this.scanWorkers) this.connect(scanWorker)
  }

  /** Ends the worker, and with it everything it runs on the GPU. */
  stop(): void {
    this.setScreening(false)
    this.worker?.terminate()
    this.worker = undefined
  }

  /** A new scan worker. It joins the running search's screening, if any. */
  attach(scanWorker: Worker): void {
    this.scanWorkers.push(scanWorker)
    if (this.worker) this.connect(scanWorker)
  }

  prepare(sessionId: number, queryJson: string): void {
    this.start()
    this.send({ type: 'gpu:prepare', sessionId, queryJson })
  }

  end(sessionId: number): void {
    this.setScreening(false)
    this.send({ type: 'gpu:end', sessionId })
  }

  /** Tells the scan workers whether to ask the GPU. */
  setScreening(on: boolean): void {
    if (this.screening === on) return
    this.screening = on
    for (const scanWorker of this.scanWorkers)
      scanWorker.postMessage({ type: 'gpu:mode', on } satisfies GpuScanRequest)
  }

  private connect(scanWorker: Worker): void {
    const { port1, port2 } = new MessageChannel()
    this.send({ type: 'gpu:port', port: port1 }, [port1])
    scanWorker.postMessage(
      { type: 'gpu:port', port: port2 } satisfies GpuScanRequest,
      [port2]
    )
    if (this.screening)
      scanWorker.postMessage({
        type: 'gpu:mode',
        on: true,
      } satisfies GpuScanRequest)
  }

  private send(message: GpuWorkerRequest, transfer: Transferable[] = []): void {
    this.worker?.postMessage(message, transfer)
  }
}
